//! Public descriptor wallet parsing and address derivation.
//!
//! This module reads the public wallet JSON produced by the `gen-descriptors`
//! family of tools (and by Bitcoin Core-oriented exports) and derives child
//! addresses and PSBT key-origin metadata from the account `xpub`.
//!
//! Only single-key descriptors are supported:
//!
//! * `pkh(KEY)`
//! * `wpkh(KEY)`
//! * `sh(wpkh(KEY))`
//! * `tr(KEY)` (key-path only)
//!
//! Each key expression may carry a `[fingerprint/path]` origin and a wildcard
//! derivation suffix (for example `xpub.../0/*`). Checksums after `#` are
//! ignored.

use std::path::Path;
use std::str::FromStr;

use bitcoin::bip32::{ChildNumber, DerivationPath, ExtendedPubKey, Fingerprint, KeySource};
use bitcoin::secp256k1::Secp256k1;
use bitcoin::{Address, Network, PublicKey, Script, ScriptBuf};
use serde::Deserialize;

use crate::error::{Error, Result};

/// The default number of receive/change indices searched when matching an
/// address to a descriptor.
pub const DEFAULT_SCAN_LIMIT: u32 = 999;

/// The script type described by a descriptor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorKind {
    /// Legacy pay-to-public-key-hash (`pkh`).
    P2pkh,
    /// Native SegWit pay-to-witness-public-key-hash (`wpkh`).
    P2wpkh,
    /// Nested SegWit pay-to-script-hash wrapping `wpkh` (`sh(wpkh)`).
    P2shP2wpkh,
    /// Taproot key-path output (`tr`, BIP86 style).
    P2tr,
}

impl DescriptorKind {
    /// Returns the snake_case name used in reports and by `sign-tx`.
    pub fn name(self) -> &'static str {
        match self {
            DescriptorKind::P2pkh => "p2pkh",
            DescriptorKind::P2wpkh => "p2wpkh",
            DescriptorKind::P2shP2wpkh => "p2sh-p2wpkh",
            DescriptorKind::P2tr => "p2tr",
        }
    }
}

/// One parsed single-key output descriptor.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedDescriptor {
    /// The script type encoded by the descriptor wrapper.
    pub kind: DescriptorKind,
    /// The account extended public key used to derive children.
    pub xpub: ExtendedPubKey,
    /// Optional key origin `(master fingerprint, path from master to xpub)`.
    pub origin: Option<KeySource>,
    /// Derivation path from `xpub` to the wildcard position (for example
    /// `/0` in `wpkh(xpub/0/*)`).
    pub xpub_path: DerivationPath,
    /// The descriptor text without its checksum.
    pub expression: String,
}

/// A key derived from a descriptor together with its address and PSBT origin.
#[derive(Debug, Clone)]
pub struct DerivedDescriptorKey {
    /// The script type of the descriptor.
    pub kind: DescriptorKind,
    /// The derived compressed public key (the untweaked internal key for P2TR).
    pub public_key: PublicKey,
    /// The derived address on the requested network.
    pub address: Address,
    /// The scriptPubKey of the derived address.
    pub script_pubkey: ScriptBuf,
    /// `(master fingerprint, full derivation path)` when the descriptor has
    /// a key origin.
    pub key_source: Option<KeySource>,
    /// The child index used at the wildcard.
    pub index: u32,
    /// The BIP32 path from the xpub to the derived key (including the index).
    pub suffix_path: DerivationPath,
}

/// Which descriptor chain an entry describes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DescriptorChain {
    /// External / receive chain.
    Receive,
    /// Internal / change chain.
    Change,
}

impl DescriptorChain {
    /// Returns the lowercase name used in reports.
    pub fn name(self) -> &'static str {
        match self {
            DescriptorChain::Receive => "receive",
            DescriptorChain::Change => "change",
        }
    }
}

/// A key found while scanning a public wallet's descriptors.
#[derive(Debug, Clone)]
pub struct FoundDescriptorKey {
    /// Index of the wallet entry in the descriptor file.
    pub wallet_index: usize,
    /// The chain the matching descriptor belongs to.
    pub chain: DescriptorChain,
    /// The derived key and its metadata.
    pub derived: DerivedDescriptorKey,
    /// The purpose recorded in the wallet entry, if present.
    pub purpose: Option<u32>,
}

/// One wallet entry from a public descriptor file.
#[derive(Debug, Clone)]
pub struct PublicWalletEntry {
    /// BIP purpose number (`44`, `49`, `84`, `86`), when present.
    pub purpose: Option<u32>,
    /// Human-readable script type string from the file, when present.
    pub script_type: Option<String>,
    /// Parsed receive descriptor.
    pub receive: ParsedDescriptor,
    /// Parsed change descriptor, when present.
    pub change: Option<ParsedDescriptor>,
}

/// A parsed public descriptor wallet file.
#[derive(Debug, Clone)]
pub struct PublicWallet {
    /// Network name recorded in the file, parsed when recognized.
    pub network: Option<Network>,
    /// Whether the file declared itself watch-only.
    pub watch_only: Option<bool>,
    /// Wallet entries in file order.
    pub entries: Vec<PublicWalletEntry>,
}

#[derive(Debug, Deserialize)]
struct WalletFileJson {
    #[serde(default)]
    network: Option<String>,
    #[serde(default)]
    watch_only: Option<bool>,
    #[serde(default)]
    wallets: Vec<WalletEntryJson>,
}

#[derive(Debug, Deserialize)]
struct WalletEntryJson {
    #[serde(default)]
    purpose: Option<u32>,
    #[serde(default)]
    script_type: Option<String>,
    descriptors: DescriptorsJson,
}

#[derive(Debug, Deserialize)]
struct DescriptorsJson {
    receive: String,
    #[serde(default)]
    change: Option<String>,
}

impl ParsedDescriptor {
    /// Parses one single-key descriptor, ignoring any `#checksum` suffix.
    ///
    /// # Errors
    ///
    /// Returns [`Error::DescriptorError`] when the descriptor is not one of the
    /// supported single-key forms, has no wildcard child, or contains an
    /// invalid xpub, origin, or derivation path.
    pub fn parse(descriptor: &str) -> Result<Self> {
        let body = descriptor
            .split_once('#')
            .map_or(descriptor, |(body, _)| body)
            .trim();

        let (kind, key_expression) = if let Some(inner) = body
            .strip_prefix("sh(wpkh(")
            .and_then(|s| s.strip_suffix("))"))
        {
            (DescriptorKind::P2shP2wpkh, inner)
        } else if let Some(inner) = body.strip_prefix("wpkh(").and_then(|s| s.strip_suffix(')')) {
            (DescriptorKind::P2wpkh, inner)
        } else if let Some(inner) = body.strip_prefix("pkh(").and_then(|s| s.strip_suffix(')')) {
            (DescriptorKind::P2pkh, inner)
        } else if let Some(inner) = body.strip_prefix("tr(").and_then(|s| s.strip_suffix(')')) {
            if inner.contains(',') {
                return Err(Error::DescriptorError(
                    "taproot script trees are not supported; expected a single tr(KEY) descriptor"
                        .into(),
                ));
            }
            (DescriptorKind::P2tr, inner)
        } else {
            return Err(Error::DescriptorError(format!(
                "unsupported descriptor '{descriptor}'; expected pkh, wpkh, sh(wpkh) or tr"
            )));
        };

        let key_expression = key_expression.trim();
        let (origin, key_and_path) = if let Some(rest) = key_expression.strip_prefix('[') {
            let (origin_text, tail) = rest.split_once(']').ok_or_else(|| {
                Error::DescriptorError(format!(
                    "malformed key origin in descriptor '{descriptor}': missing ']':"
                ))
            })?;
            (Some(parse_key_origin(origin_text)?), tail.trim())
        } else {
            (None, key_expression)
        };

        let mut parts = key_and_path.split('/');
        let xpub_text = parts.next().unwrap_or_default();
        let xpub = ExtendedPubKey::from_str(xpub_text).map_err(|error| {
            Error::DescriptorError(format!(
                "invalid extended public key '{xpub_text}' in descriptor '{descriptor}': {error}"
            ))
        })?;

        let suffix: Vec<&str> = parts.collect();
        let Some((wildcard, fixed)) = suffix.split_last() else {
            return Err(Error::DescriptorError(format!(
                "descriptor '{descriptor}' is missing a wildcard derivation suffix"
            )));
        };
        if *wildcard != "*" {
            return Err(Error::DescriptorError(format!(
                "descriptor '{descriptor}' must end with '/*'"
            )));
        }

        let mut xpub_path = Vec::with_capacity(fixed.len());
        for component in fixed {
            if component.is_empty() {
                return Err(Error::DescriptorError(format!(
                    "empty derivation path component in descriptor '{descriptor}'"
                )));
            }
            if component.contains('*') {
                return Err(Error::DescriptorError(format!(
                    "wildcard must be the final path component in descriptor '{descriptor}'"
                )));
            }
            let child = ChildNumber::from_str(component).map_err(|error| {
                Error::DescriptorError(format!(
                    "invalid derivation component '{component}' in descriptor '{descriptor}': {error}"
                ))
            })?;
            if child.is_hardened() {
                return Err(Error::DescriptorError(format!(
                    "cannot derive hardened child '{component}' from xpub in descriptor '{descriptor}'"
                )));
            }
            xpub_path.push(child);
        }

        Ok(ParsedDescriptor {
            kind,
            xpub,
            origin,
            xpub_path: DerivationPath::from(xpub_path),
            expression: body.to_string(),
        })
    }

    /// Derives the child at `index` and returns its address and key metadata.
    ///
    /// # Errors
    ///
    /// Returns an error when `index` is not a valid non-hardened child index,
    /// BIP32 derivation fails, or the address cannot be built.
    pub fn derive_at(&self, index: u32, network: Network) -> Result<DerivedDescriptorKey> {
        let index_child = ChildNumber::from_normal_idx(index).map_err(|error| {
            Error::InvalidParameter(format!("invalid derivation index {index}: {error}"))
        })?;
        let secp = Secp256k1::verification_only();
        let mut path: Vec<ChildNumber> = self.xpub_path.as_ref().to_vec();
        path.push(index_child);
        let derived = self.xpub.derive_pub(&secp, &path).map_err(|error| {
            Error::Custom(format!(
                "failed to derive child {index} from descriptor '{}': {error}",
                self.expression
            ))
        })?;
        self.build_key(
            derived.public_key,
            index,
            DerivationPath::from(path),
            network,
        )
    }

    /// Searches indices `0..=limit` for a derived child whose scriptPubKey
    /// matches `script`.
    ///
    /// # Errors
    ///
    /// Returns an error when the scan range exceeds the non-hardened index
    /// space or BIP32 derivation fails.
    pub fn find_index_by_script(
        &self,
        script: &Script,
        network: Network,
        limit: u32,
    ) -> Result<Option<DerivedDescriptorKey>> {
        if u64::from(limit) >= u64::from(u32::MAX >> 1) {
            return Err(Error::InvalidParameter(format!(
                "scan limit {limit} exceeds the non-hardened BIP32 index range"
            )));
        }

        let secp = Secp256k1::verification_only();
        let base = if self.xpub_path.is_empty() {
            self.xpub
        } else {
            self.xpub
                .derive_pub(&secp, &self.xpub_path)
                .map_err(|error| {
                    Error::Custom(format!(
                        "failed to derive descriptor path from '{}': {error}",
                        self.expression
                    ))
                })?
        };
        let fixed_path: Vec<ChildNumber> = self.xpub_path.as_ref().to_vec();

        for index in 0..=limit {
            let child = ChildNumber::from_normal_idx(index).map_err(|error| {
                Error::InvalidParameter(format!("invalid derivation index {index}: {error}"))
            })?;
            let derived = base.derive_pub(&secp, &[child]).map_err(|error| {
                Error::Custom(format!(
                    "failed to derive child {index} from descriptor '{}': {error}",
                    self.expression
                ))
            })?;
            let mut suffix = fixed_path.clone();
            suffix.push(child);
            let key = self.build_key(
                derived.public_key,
                index,
                DerivationPath::from(suffix),
                network,
            )?;
            if key.script_pubkey == *script {
                return Ok(Some(key));
            }
        }

        Ok(None)
    }

    fn build_key(
        &self,
        public_key_inner: bitcoin::secp256k1::PublicKey,
        index: u32,
        suffix_path: DerivationPath,
        network: Network,
    ) -> Result<DerivedDescriptorKey> {
        let public_key = PublicKey::new(public_key_inner);
        let secp = Secp256k1::verification_only();
        let address = match self.kind {
            DescriptorKind::P2pkh => Address::p2pkh(&public_key, network),
            DescriptorKind::P2wpkh => Address::p2wpkh(&public_key, network).map_err(|error| {
                Error::InvalidAddress(format!("cannot build P2WPKH address: {error}"))
            })?,
            DescriptorKind::P2shP2wpkh => {
                Address::p2shwpkh(&public_key, network).map_err(|error| {
                    Error::InvalidAddress(format!("cannot build P2SH-P2WPKH address: {error}"))
                })?
            }
            DescriptorKind::P2tr => {
                let (internal_key, _) = public_key_inner.x_only_public_key();
                Address::p2tr(&secp, internal_key, None, network)
            }
        };
        let script_pubkey = address.script_pubkey();
        let key_source = self
            .origin
            .as_ref()
            .map(|(fingerprint, origin_path)| (*fingerprint, origin_path.extend(&suffix_path)));

        Ok(DerivedDescriptorKey {
            kind: self.kind,
            public_key,
            address,
            script_pubkey,
            key_source,
            index,
            suffix_path,
        })
    }
}

impl DerivedDescriptorKey {
    /// Returns the derivation path as a string (`m/...`) when an origin exists.
    pub fn derivation_string(&self) -> Option<String> {
        self.key_source.as_ref().map(|(_, path)| path.to_string())
    }

    /// Returns the master fingerprint as lowercase hex when an origin exists.
    pub fn master_fingerprint_string(&self) -> Option<String> {
        self.key_source
            .as_ref()
            .map(|(fingerprint, _)| fingerprint.to_string())
    }
}

impl PublicWallet {
    /// Parses a public wallet descriptor JSON document.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Json`] for malformed JSON and [`Error::DescriptorError`]
    /// when the document has no wallets or a descriptor is unsupported.
    pub fn from_json_str(raw: &str) -> Result<Self> {
        let parsed: WalletFileJson = serde_json::from_str(raw)?;
        if parsed.wallets.is_empty() {
            return Err(Error::DescriptorError(
                "wallet descriptor JSON contains no wallets".into(),
            ));
        }

        let network = match parsed.network.as_deref() {
            Some(value) => Some(parse_network_name(value).ok_or_else(|| {
                Error::InvalidNetwork(format!("invalid wallet network '{value}'"))
            })?),
            None => None,
        };

        let mut entries = Vec::with_capacity(parsed.wallets.len());
        for (index, entry) in parsed.wallets.into_iter().enumerate() {
            let receive = ParsedDescriptor::parse(&entry.descriptors.receive).map_err(|error| {
                Error::DescriptorError(format!("wallet[{index}] receive descriptor: {error}"))
            })?;
            let change = entry
                .descriptors
                .change
                .as_deref()
                .filter(|value| !value.trim().is_empty())
                .map(|descriptor| {
                    ParsedDescriptor::parse(descriptor).map_err(|error| {
                        Error::DescriptorError(format!(
                            "wallet[{index}] change descriptor: {error}"
                        ))
                    })
                })
                .transpose()?;
            entries.push(PublicWalletEntry {
                purpose: entry.purpose,
                script_type: entry.script_type,
                receive,
                change,
            });
        }

        Ok(PublicWallet {
            network,
            watch_only: parsed.watch_only,
            entries,
        })
    }

    /// Reads and parses a public wallet descriptor JSON file.
    ///
    /// # Errors
    ///
    /// Returns [`Error::Io`] when the file cannot be read, or any error from
    /// [`PublicWallet::from_json_str`].
    pub fn from_file(path: &Path) -> Result<Self> {
        let raw = std::fs::read_to_string(path)?;
        Self::from_json_str(&raw)
    }

    /// Returns the wallet entry at `index`.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidParameter`] when `index` is out of bounds.
    pub fn entry(&self, index: usize) -> Result<&PublicWalletEntry> {
        self.entries.get(index).ok_or_else(|| {
            Error::InvalidParameter(format!(
                "wallet index {index} out of range (file has {} wallet entries)",
                self.entries.len()
            ))
        })
    }

    /// Derives a change address from the selected entry's change descriptor.
    ///
    /// # Errors
    ///
    /// Returns an error when the entry has no change descriptor or derivation
    /// fails.
    pub fn derive_change(
        &self,
        wallet_index: usize,
        index: u32,
        network: Network,
    ) -> Result<DerivedDescriptorKey> {
        let entry = self.entry(wallet_index)?;
        let change = entry.change.as_ref().ok_or_else(|| {
            Error::DescriptorError(format!("wallet[{wallet_index}] has no change descriptor"))
        })?;
        change.derive_at(index, network)
    }

    /// Returns the first descriptor entry whose receive or change chain derives
    /// `script` within indices `0..=scan_limit`.
    ///
    /// # Errors
    ///
    /// Returns an error when the scan limit is invalid or derivation fails.
    pub fn find_derived_by_script(
        &self,
        script: &Script,
        network: Network,
        scan_limit: u32,
    ) -> Result<Option<FoundDescriptorKey>> {
        for (wallet_index, entry) in self.entries.iter().enumerate() {
            if let Some(derived) = entry
                .receive
                .find_index_by_script(script, network, scan_limit)?
            {
                return Ok(Some(FoundDescriptorKey {
                    wallet_index,
                    chain: DescriptorChain::Receive,
                    derived,
                    purpose: entry.purpose,
                }));
            }
            if let Some(change) = &entry.change {
                if let Some(derived) = change.find_index_by_script(script, network, scan_limit)? {
                    return Ok(Some(FoundDescriptorKey {
                        wallet_index,
                        chain: DescriptorChain::Change,
                        derived,
                        purpose: entry.purpose,
                    }));
                }
            }
        }
        Ok(None)
    }

    /// Validates that the extended public keys use the requested network
    /// family.
    ///
    /// Mainnet wallets must use mainnet xpubs; testnet, signet and regtest
    /// wallets use testnet-family extended keys.
    ///
    /// # Errors
    ///
    /// Returns [`Error::InvalidNetwork`] on a mismatch.
    pub fn validate_network(&self, network: Network) -> Result<()> {
        let expects_mainnet = network == Network::Bitcoin;
        for (index, entry) in self.entries.iter().enumerate() {
            let mut xpubs = vec![(&entry.receive.xpub, DescriptorChain::Receive)];
            if let Some(change) = &entry.change {
                xpubs.push((&change.xpub, DescriptorChain::Change));
            }
            for (xpub, chain) in xpubs {
                if (xpub.network == Network::Bitcoin) != expects_mainnet {
                    return Err(Error::InvalidNetwork(format!(
                        "wallet[{index}] {} xpub is for {:?}, incompatible with {network}",
                        chain.name(),
                        xpub.network
                    )));
                }
            }
        }
        Ok(())
    }
}

fn parse_key_origin(origin: &str) -> Result<KeySource> {
    let mut parts = origin.split('/');
    let fingerprint_text = parts.next().unwrap_or_default();
    if fingerprint_text.len() != 8 {
        return Err(Error::DescriptorError(format!(
            "invalid key origin fingerprint '{fingerprint_text}': expected 8 hex characters"
        )));
    }
    let fingerprint = Fingerprint::from_str(fingerprint_text).map_err(|error| {
        Error::DescriptorError(format!(
            "invalid key origin fingerprint '{fingerprint_text}': {error}"
        ))
    })?;
    let mut path = Vec::new();
    for component in parts {
        if component.is_empty() {
            return Err(Error::DescriptorError(format!(
                "empty component in key origin '{origin}'"
            )));
        }
        let child = ChildNumber::from_str(component).map_err(|error| {
            Error::DescriptorError(format!(
                "invalid key origin component '{component}': {error}"
            ))
        })?;
        path.push(child);
    }
    Ok((fingerprint, DerivationPath::from(path)))
}

fn parse_network_name(value: &str) -> Option<Network> {
    match value.trim().to_ascii_lowercase().as_str() {
        "mainnet" | "main" | "bitcoin" | "btc" => Some(Network::Bitcoin),
        "testnet" | "testnet3" | "testnet4" | "test" => Some(Network::Testnet),
        "signet" => Some(Network::Signet),
        "regtest" | "reg" => Some(Network::Regtest),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const XPUB: &str = "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V";
    const RECEIVE_DESC: &str = "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#afwvtk2s";
    const CHANGE_DESC: &str = "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/1/*)#vatdkr6g";

    fn wallet_json() -> String {
        format!(
            r#"{{
                "network": "mainnet",
                "watch_only": true,
                "wallets": [{{
                    "purpose": 84,
                    "script_type": "native segwit (P2WPKH)",
                    "descriptors": {{
                        "receive": "{RECEIVE_DESC}",
                        "change": "{CHANGE_DESC}"
                    }}
                }}]
            }}"#
        )
    }

    #[test]
    fn parses_bip84_public_wallet_and_derives_vector_address() {
        let wallet = PublicWallet::from_json_str(&wallet_json()).unwrap();
        let entry = wallet.entry(0).unwrap();
        let derived = entry.receive.derive_at(0, Network::Bitcoin).unwrap();

        assert_eq!(
            derived.address.to_string(),
            "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"
        );
        assert_eq!(derived.kind, DescriptorKind::P2wpkh);
        assert_eq!(
            derived.derivation_string().as_deref(),
            Some("m/84'/0'/0'/0/0")
        );
        assert_eq!(
            derived.master_fingerprint_string().as_deref(),
            Some("73c5da0a")
        );
    }

    #[test]
    fn finds_address_by_script_across_indices() {
        let wallet = PublicWallet::from_json_str(&wallet_json()).unwrap();
        let entry = wallet.entry(0).unwrap();
        let expected = entry.receive.derive_at(0, Network::Bitcoin).unwrap();

        let found = wallet
            .find_derived_by_script(&expected.script_pubkey, Network::Bitcoin, 10)
            .unwrap()
            .expect("address should be found");

        assert_eq!(found.chain, DescriptorChain::Receive);
        assert_eq!(found.derived.index, 0);
        assert_eq!(found.derived.address, expected.address);
    }

    #[test]
    fn derives_change_address_from_change_descriptor() {
        let wallet = PublicWallet::from_json_str(&wallet_json()).unwrap();
        let change = wallet.derive_change(0, 0, Network::Bitcoin).unwrap();

        assert_eq!(change.kind, DescriptorKind::P2wpkh);
        assert_eq!(
            change.derivation_string().as_deref(),
            Some("m/84'/0'/0'/1/0")
        );
        assert_ne!(
            change.address.to_string(),
            "bc1qcr8te4kr609gcawutmrza0j4xv80jy8z306fyu"
        );
    }

    #[test]
    fn parses_all_single_key_descriptor_kinds() {
        let cases = [
            (
                format!("pkh([73c5da0a/44'/0'/0']{XPUB}/0/*)"),
                DescriptorKind::P2pkh,
            ),
            (
                format!("wpkh([73c5da0a/84'/0'/0']{XPUB}/0/*)"),
                DescriptorKind::P2wpkh,
            ),
            (
                format!("sh(wpkh([73c5da0a/49'/0'/0']{XPUB}/0/*))"),
                DescriptorKind::P2shP2wpkh,
            ),
            (
                format!("tr([73c5da0a/86'/0'/0']{XPUB}/0/*)"),
                DescriptorKind::P2tr,
            ),
        ];

        for (descriptor, expected_kind) in cases {
            let parsed = ParsedDescriptor::parse(&descriptor).unwrap();
            assert_eq!(parsed.kind, expected_kind);
            let derived = parsed.derive_at(0, Network::Bitcoin).unwrap();
            assert_eq!(derived.kind, expected_kind);
            assert!(!derived.script_pubkey.is_empty());
        }
    }

    #[test]
    fn rejects_unsupported_descriptor() {
        let err = ParsedDescriptor::parse(&format!("wsh(multi(2,{XPUB}/0/*))")).unwrap_err();

        assert!(err.to_string().contains("unsupported descriptor"));
    }

    #[test]
    fn rejects_hardened_derivation_after_xpub() {
        let err = ParsedDescriptor::parse(&format!("wpkh({XPUB}/0'/1/*)")).unwrap_err();

        assert!(err.to_string().contains("hardened"));
    }

    #[test]
    fn rejects_network_mismatch() {
        let wallet = PublicWallet::from_json_str(&wallet_json()).unwrap();

        let err = wallet.validate_network(Network::Testnet).unwrap_err();

        assert!(err.to_string().contains("incompatible"));
    }
}
