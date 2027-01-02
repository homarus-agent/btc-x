//! JSON payload types emitted by the generation tools.

use serde::Serialize;

/// A single derived address and the keys behind it.
#[derive(Debug, Clone, Serialize)]
pub struct AddressRecord {
    /// Zero based address index, or `null` for templates without an index.
    pub index: Option<u32>,
    /// The BIP32 path this record was derived from, matching Electrum's
    /// `derivation` field.
    pub derivation: String,
    /// The encoded mainnet address.
    pub address: String,
    /// The compressed public key, hex encoded.
    pub public_key: String,
    /// The raw 32-byte private key, hex encoded.
    pub private_key: String,
    /// The private key in Wallet Import Format.
    pub private_key_wif: String,
}

/// The document produced by each `m-...` derivation tool.
#[derive(Debug, Clone, Serialize)]
pub struct DerivationReport {
    /// The BIP39 mnemonic the addresses were derived from.
    pub bip39_mnemonic: String,
    /// The optional BIP39 passphrase (empty by default).
    pub bip39_passphrase: String,
    /// The BIP39 seed, hex encoded.
    pub bip39_seed: String,
    /// Human readable description of the derivation scheme, including its path
    /// and script type.
    pub script_type: String,
    /// The account level extended public key, when the wallet exposes one,
    /// matching Electrum's `xpub` field.
    pub xpub: Option<String>,
    /// The account level extended private key, when the wallet exposes one,
    /// matching Electrum's `xprv` field.
    pub xprv: Option<String>,
    /// Every derived address, in index order.
    pub addresses: Vec<AddressRecord>,
}

/// One address produced by the `all-address-types` template walk.
///
/// This repeats the scheme on every entry, which the `m-...` tools do not.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateAddress {
    /// Zero based address index, or `null` for templates without an index.
    pub index: Option<u32>,
    /// The BIP32 path this record was derived from, matching Electrum's
    /// `derivation` field.
    pub derivation: String,
    /// The script type used to encode the key.
    pub script_type: String,
    /// The encoded mainnet address.
    pub address: String,
    /// The compressed public key, hex encoded.
    pub public_key: String,
    /// The raw 32-byte private key, hex encoded.
    pub private_key: String,
    /// The private key in Wallet Import Format.
    pub private_key_wif: String,
}

/// One derivation template's worth of addresses in the `all-address-types` output.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateGroup {
    /// The template name exactly as configured, for example `m-44h-0h-0h-0-i`.
    pub template: String,
    /// The script type implied by the template's purpose.
    pub script_type: String,
    /// The template rendered as a human readable derivation pattern.
    pub derivation_pattern: String,
    /// The addresses produced for this template.
    pub addresses: Vec<TemplateAddress>,
}

/// The document produced by a brain wallet tool.
#[derive(Debug, Clone, Serialize)]
pub struct BrainWalletReport {
    /// Human readable description of the wallet scheme and script type.
    pub script_type: &'static str,
    /// Warning shown with every brain wallet.
    pub description: &'static str,
    /// The uncompressed-key P2PKH address.
    pub address: String,
    /// The 65-byte uncompressed public key, hex encoded.
    pub public_key: String,
    /// The SHA-256 digest of the passphrase, hex encoded.
    pub private_key: String,
    /// The uncompressed private key in Wallet Import Format.
    pub private_key_wif: String,
}

/// The document produced by the Bitcoin v0.1 style key generator.
#[derive(Debug, Clone, Serialize)]
pub struct V01KeyReport {
    /// Human readable description of the wallet scheme and script type.
    pub script_type: &'static str,
    /// The raw 32-byte private key, hex encoded.
    pub private_key: String,
    /// The uncompressed private key in Wallet Import Format.
    pub private_key_wif_uncompressed: String,
    /// The 65-byte uncompressed public key, hex encoded.
    pub public_key_uncompressed: String,
    /// RIPEMD-160(SHA-256(pubkey)), hex encoded.
    pub hash160: String,
    /// The uncompressed-key P2PKH address.
    pub address: String,
    /// The OpenSSL DER `ECPrivateKey` blob stored by Bitcoin v0.1, hex encoded.
    pub openssl_der_private_key_hex: String,
}

/// The document produced by the mnemonic generation tool.
#[derive(Debug, Clone, Serialize)]
pub struct GeneratedMnemonicReport {
    /// Human readable description of the mnemonic style in use.
    pub description: &'static str,
    /// The generated words, space separated.
    pub bip39_mnemonic: String,
    /// The derived seed, hex encoded.
    pub bip39_seed: String,
    /// The BIP32 master key of the seed, serialised as `xprv`, matching
    /// Electrum's `xprv` field.
    pub xprv: String,
}

/// The document produced by the `all-address-types` tool.
#[derive(Debug, Clone, Serialize)]
pub struct TemplateReport {
    /// Every derivation template's worth of addresses, in output order.
    pub templates: Vec<TemplateGroup>,
}
