//! Address and WIF encoders for the supported Bitcoin networks.

use bitcoin::key::UntweakedPublicKey;
use bitcoin::secp256k1::{Secp256k1, SecretKey};
use bitcoin::{Address, CompressedPublicKey, PrivateKey, PublicKey, XOnlyPublicKey};

use crate::error::{GenError, Result};
use crate::network::Network;

/// The mainnet address encodings used by the generation tools.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AddressScheme {
    /// Legacy `1...` pay-to-public-key-hash (BIP44).
    P2pkh,
    /// `3...` P2SH-wrapped P2WPKH (BIP49).
    P2shP2wpkh,
    /// `bc1q...` native SegWit pay-to-witness-public-key-hash (BIP84).
    P2wpkh,
    /// `bc1p...` Taproot output (BIP86).
    P2tr,
}

impl AddressScheme {
    /// Resolves the textual name used in the JSON output.
    ///
    /// Returns `None` for unknown names.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "p2pkh" => Some(Self::P2pkh),
            "p2sh-p2wpkh" => Some(Self::P2shP2wpkh),
            "p2wpkh" => Some(Self::P2wpkh),
            "p2tr" => Some(Self::P2tr),
            _ => None,
        }
    }

    /// The textual name used in the JSON output.
    pub const fn name(self) -> &'static str {
        match self {
            Self::P2pkh => "p2pkh",
            Self::P2shP2wpkh => "p2sh-p2wpkh",
            Self::P2wpkh => "p2wpkh",
            Self::P2tr => "p2tr",
        }
    }

    /// The common name used in the human readable `script_type` output.
    pub const fn common_name(self) -> &'static str {
        match self {
            Self::P2pkh => "Legacy P2PKH",
            Self::P2shP2wpkh => "Nested SegWit P2SH-P2WPKH",
            Self::P2wpkh => "Native SegWit P2WPKH",
            Self::P2tr => "Taproot P2TR",
        }
    }

    /// Encodes `public_key` into a mainnet address for this scheme.
    ///
    /// # Errors
    /// Returns [`GenError::Address`] when the key cannot be compressed or the
    /// address cannot be built.
    pub fn encode(self, public_key: &PublicKey) -> Result<Address> {
        self.encode_on(public_key, Network::Mainnet)
    }

    /// Encodes `public_key` into an address for `network` and this scheme.
    ///
    /// # Errors
    /// Returns [`GenError::Address`] when the key cannot be compressed or the
    /// address cannot be built.
    pub fn encode_on(self, public_key: &PublicKey, network: Network) -> Result<Address> {
        let bitcoin_network = network.bitcoin();
        let address = match self {
            Self::P2pkh => Address::p2pkh(public_key, bitcoin_network),
            Self::P2wpkh => Address::p2wpkh(&compressed(public_key)?, bitcoin_network),
            Self::P2shP2wpkh => Address::p2shwpkh(&compressed(public_key)?, bitcoin_network),
            Self::P2tr => {
                let untweaked = UntweakedPublicKey::from(XOnlyPublicKey::from(*public_key));
                Address::p2tr(&Secp256k1::new(), untweaked, None, bitcoin_network)
            }
        };
        Ok(address)
    }
}

/// Encodes `secret` as a compressed mainnet WIF string (starts with `K` or `L`).
///
/// # Errors
/// Never fails today; the result type keeps the encoder API uniform with
/// [`AddressScheme::encode`].
pub fn wif_compressed(secret: &SecretKey) -> Result<String> {
    wif_compressed_on(secret, Network::Mainnet)
}

/// Encodes `secret` as a compressed WIF string for `network`.
///
/// # Errors
/// Never fails today; the result type keeps the encoder API uniform with
/// [`AddressScheme::encode_on`].
pub fn wif_compressed_on(secret: &SecretKey, network: Network) -> Result<String> {
    Ok(to_wif(*secret, true, network))
}

/// Encodes `secret` as an uncompressed mainnet WIF string (starts with `5`).
///
/// # Errors
/// Never fails today; the result type keeps the encoder API uniform with
/// [`AddressScheme::encode`].
pub fn wif_uncompressed(secret: &SecretKey) -> Result<String> {
    wif_uncompressed_on(secret, Network::Mainnet)
}

/// Encodes `secret` as an uncompressed WIF string for `network`.
///
/// # Errors
/// Never fails today; the result type keeps the encoder API uniform with
/// [`AddressScheme::encode_on`].
pub fn wif_uncompressed_on(secret: &SecretKey, network: Network) -> Result<String> {
    Ok(to_wif(*secret, false, network))
}

fn to_wif(secret: SecretKey, compressed: bool, network: Network) -> String {
    let private = PrivateKey {
        compressed,
        network: network.bitcoin().into(),
        inner: secret,
    };
    private.to_wif()
}

/// Encodes `public_key` as a mainnet P2PKH address, honouring the key's
/// compression flag (brain wallets use uncompressed keys).
///
/// # Errors
/// Propagates any failure from [`AddressScheme::encode`].
pub fn p2pkh_address(public_key: &PublicKey) -> Result<Address> {
    AddressScheme::P2pkh.encode(public_key)
}

/// Encodes `public_key` as a P2PKH address for `network`.
///
/// # Errors
/// Propagates any failure from [`AddressScheme::encode_on`].
pub fn p2pkh_address_on(public_key: &PublicKey, network: Network) -> Result<Address> {
    AddressScheme::P2pkh.encode_on(public_key, network)
}

fn compressed(public_key: &PublicKey) -> Result<CompressedPublicKey> {
    CompressedPublicKey::try_from(*public_key)
        .map_err(|_| GenError::InvalidKey("public key cannot be compressed".to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Compressed public key of the private key 1.
    fn one_key() -> PublicKey {
        let mut secret = [0u8; 32];
        secret[31] = 1;
        let secret = SecretKey::from_slice(&secret).expect("valid secret");
        PublicKey::new(secret.public_key(&Secp256k1::new()))
    }

    #[test]
    fn encodes_a_known_p2pkh_address() {
        let address = AddressScheme::P2pkh.encode(&one_key()).expect("encodes");

        // BIP44 test vector, private key 1.
        assert_eq!(address.to_string(), "1BgGZ9tcN4rm9KBzDn7KprQz87SZ26SAMH");
    }

    #[test]
    fn encodes_a_known_p2sh_p2wpkh_address() {
        let address = AddressScheme::P2shP2wpkh
            .encode(&one_key())
            .expect("encodes");

        // BIP49 test vector, private key 1.
        assert_eq!(address.to_string(), "3JvL6Ymt8MVWiCNHC7oWU6nLeHNJKLZGLN");
    }

    #[test]
    fn encodes_a_known_p2wpkh_address() {
        let address = AddressScheme::P2wpkh.encode(&one_key()).expect("encodes");

        // BIP84 test vector, private key 1.
        assert_eq!(
            address.to_string(),
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4"
        );
    }

    #[test]
    fn encodes_a_known_p2tr_address() {
        let address = AddressScheme::P2tr.encode(&one_key()).expect("encodes");

        // BIP86 test vector, private key 1.
        assert_eq!(
            address.to_string(),
            "bc1pmfr3p9j00pfxjh0zmgp99y8zftmd3s5pmedqhyptwy6lm87hf5sspknck9"
        );
    }

    #[test]
    fn encodes_compressed_and_uncompressed_wif() {
        let mut secret = [0u8; 32];
        secret[31] = 1;
        let secret = SecretKey::from_slice(&secret).expect("valid secret");

        assert!(wif_compressed(&secret).expect("encodes").starts_with('K'));
        assert!(wif_uncompressed(&secret).expect("encodes").starts_with('5'));
    }

    #[test]
    fn exposes_machine_and_common_names() {
        assert_eq!(AddressScheme::P2pkh.name(), "p2pkh");
        assert_eq!(AddressScheme::P2shP2wpkh.name(), "p2sh-p2wpkh");
        assert_eq!(AddressScheme::P2wpkh.name(), "p2wpkh");
        assert_eq!(AddressScheme::P2tr.name(), "p2tr");

        assert_eq!(AddressScheme::P2pkh.common_name(), "Legacy P2PKH");
        assert_eq!(
            AddressScheme::P2shP2wpkh.common_name(),
            "Nested SegWit P2SH-P2WPKH"
        );
        assert_eq!(AddressScheme::P2wpkh.common_name(), "Native SegWit P2WPKH");
        assert_eq!(AddressScheme::P2tr.common_name(), "Taproot P2TR");
    }

    #[test]
    fn unknown_scheme_names_are_rejected() {
        assert!(AddressScheme::from_name("p2wpkh").is_some());
        assert!(AddressScheme::from_name("p2wsh").is_none());
    }
}
