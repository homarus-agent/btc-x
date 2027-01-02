//! Bitcoin v0.1 style key generation.
//!
//! Replicates the key material produced by the original 2009 software:
//!
//! * a random 256-bit secp256k1 private key,
//! * an **uncompressed** 65-byte public key (prefix `0x04`),
//! * a P2PKH address, and
//! * the private key serialised as an OpenSSL `ECPrivateKey` DER blob, which is
//!   what v0.1 stored in `wallet.dat`.
//!
//! The uncompressed WIF form is also included so the key can be imported into
//! modern wallets.

use bitcoin::hashes::{hash160, Hash};
use bitcoin::secp256k1::{Secp256k1, SecretKey};
use bitcoin::PublicKey;
use rand::rngs::OsRng;

use crate::address::{p2pkh_address_on, wif_uncompressed_on};
use crate::error::{GenError, Result};
use crate::network::Network;
use crate::report::V01KeyReport;

/// Description attached to every v0.1 style key report.
pub const ADDRESS_TYPE: &str = "Bitcoin v0.1 (random key, uncompressed pubkey, Legacy P2PKH)";

/// P2PKH address expected for private key `1`.
pub const SELFTEST_ADDRESS: &str = "1EHNa6Q4Jz2uvNExL497mE43ikXhwF6kZm";

/// Uncompressed WIF expected for private key `1` on mainnet.
pub const SELFTEST_WIF: &str = "5HpHagT65TZzG1PH3CSu63k8DbpvD8s5ip4nEB3kEsreAnchuDf";

/// Testnet P2PKH address expected for private key `1`.
pub const SELFTEST_TESTNET_ADDRESS: &str = "mtoKs9V381UAhUia3d7Vb9GNak8Qvmcsme";

/// Testnet uncompressed WIF expected for private key `1`.
pub const SELFTEST_TESTNET_WIF: &str = "91avARGdfge8E4tZfYLoxeJ5sGBdNJQH4kvjJoQFacbgwmaKkrx";

/// Generates a brand new random key and reports its v0.1 style encodings.
///
/// # Errors
/// Propagates any failure from [`build`].
pub fn generate() -> Result<V01KeyReport> {
    generate_on(Network::Mainnet)
}

/// Generates a brand new random key for `network`.
///
/// # Errors
/// Propagates any failure from [`build_on`].
pub fn generate_on(network: Network) -> Result<V01KeyReport> {
    let secret = SecretKey::new(&mut OsRng);
    build_on(&secret, network)
}

/// Builds the mainnet report for an existing `secret`.
///
/// # Errors
/// Returns [`GenError::Address`] or [`GenError::InvalidKey`] when the public key
/// cannot be encoded.
pub fn build(secret: &SecretKey) -> Result<V01KeyReport> {
    build_on(secret, Network::Mainnet)
}

/// Builds the report for `secret` on `network`.
///
/// # Errors
/// Returns [`GenError::Address`] or [`GenError::InvalidKey`] when the public key
/// cannot be encoded.
pub fn build_on(secret: &SecretKey, network: Network) -> Result<V01KeyReport> {
    let secp = Secp256k1::new();
    let public = PublicKey::new_uncompressed(secret.public_key(&secp));
    let uncompressed = public.inner.serialize_uncompressed();
    let hash = hash160::Hash::hash(&uncompressed);

    Ok(V01KeyReport {
        script_type: ADDRESS_TYPE,
        private_key: hex::encode(secret.secret_bytes()),
        private_key_wif_uncompressed: wif_uncompressed_on(secret, network)?,
        public_key_uncompressed: hex::encode(uncompressed),
        hash160: hex::encode(hash.as_byte_array()),
        address: p2pkh_address_on(&public, network)?.to_string(),
        openssl_der_private_key_hex: hex::encode(openssl_der_privkey(secret, &uncompressed)),
    })
}

/// Parses a hexadecimal private key, accepting short values and a `0x` prefix.
///
/// # Errors
/// Returns [`GenError::Usage`] when the input is not hexadecimal or does not
/// represent a secret key in the secp256k1 range.
pub fn parse_secret(input: &str) -> Result<SecretKey> {
    let value = input
        .strip_prefix("0x")
        .or_else(|| input.strip_prefix("0X"))
        .unwrap_or(input);

    if value.is_empty() || !value.chars().all(|char| char.is_ascii_hexdigit()) {
        return Err(GenError::Usage(
            "Private key must be 64 hex characters.".to_string(),
        ));
    }

    if value.len() > 64 {
        return Err(out_of_range());
    }

    let mut bytes = [0u8; 32];
    let padded = format!("{value:0>64}");
    hex::decode_to_slice(&padded, &mut bytes)
        .map_err(|_| GenError::Usage("Private key must be 64 hex characters.".to_string()))?;

    SecretKey::from_slice(&bytes).map_err(|_| out_of_range())
}

/// Serialises `secret` the way OpenSSL's `i2d_ECPrivateKey()` does with the
/// secp256k1 curve OID included.
///
/// This is the `CPrivKey` blob Bitcoin v0.1 stored in `wallet.dat`.
pub fn openssl_der_privkey(secret: &SecretKey, uncompressed_public: &[u8]) -> Vec<u8> {
    let mut der = Vec::with_capacity(118);

    der.extend_from_slice(&[0x30, 0x74]); // SEQUENCE, 116 bytes
    der.extend_from_slice(&[0x02, 0x01, 0x01]); // version = 1
    der.extend_from_slice(&[0x04, 0x20]); // OCTET STRING, 32-byte private key
    der.extend_from_slice(&secret.secret_bytes());
    der.extend_from_slice(&[0xa0, 0x07, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a]); // secp256k1 OID
    der.extend_from_slice(&[0xa1, 0x44, 0x03, 0x42, 0x00]); // BIT STRING, 65-byte public key
    der.extend_from_slice(uncompressed_public);

    der
}

/// Builds the report for the well known private key `1` test vector.
///
/// # Errors
/// Propagates any failure from [`parse_secret`] or [`build`].
pub fn selftest_report() -> Result<V01KeyReport> {
    selftest_report_on(Network::Mainnet)
}

/// Builds the report for the well known private key `1` test vector on `network`.
///
/// # Errors
/// Propagates any failure from [`parse_secret`] or [`build_on`].
pub fn selftest_report_on(network: Network) -> Result<V01KeyReport> {
    let secret = parse_secret("1")?;
    build_on(&secret, network)
}

/// Returns the expected selftest P2PKH address for `network`.
pub const fn selftest_address(network: Network) -> &'static str {
    if network.is_mainnet() {
        SELFTEST_ADDRESS
    } else {
        SELFTEST_TESTNET_ADDRESS
    }
}

/// Returns the expected selftest uncompressed WIF for `network`.
pub const fn selftest_wif(network: Network) -> &'static str {
    if network.is_mainnet() {
        SELFTEST_WIF
    } else {
        SELFTEST_TESTNET_WIF
    }
}

/// Checks the implementation against the well known private key `1` vector.
///
/// # Errors
/// Propagates any failure from [`selftest_report`].
pub fn selftest() -> Result<bool> {
    selftest_on(Network::Mainnet)
}

/// Checks the implementation for `network` against the private key `1` vector.
///
/// # Errors
/// Propagates any failure from [`selftest_report_on`].
pub fn selftest_on(network: Network) -> Result<bool> {
    let report = selftest_report_on(network)?;

    Ok(report.address == selftest_address(network)
        && report.private_key_wif_uncompressed == selftest_wif(network))
}

fn out_of_range() -> GenError {
    GenError::Usage("Private key out of range for secp256k1.".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_the_known_private_key_one_vector() {
        let secret = parse_secret("1").expect("valid key");
        let report = build(&secret).expect("builds");

        assert_eq!(report.address, SELFTEST_ADDRESS);
        assert_eq!(report.private_key_wif_uncompressed, SELFTEST_WIF);
        assert_eq!(
            report.private_key,
            "0000000000000000000000000000000000000000000000000000000000000001"
        );
        assert_eq!(report.hash160, "91b24bf9f5288532960ac687abb035127b1d28a5");
        assert!(report.public_key_uncompressed.starts_with("04"));
        assert_eq!(report.public_key_uncompressed.len(), 130);
    }

    #[test]
    fn der_blob_matches_the_openssl_layout() {
        let secret = parse_secret("1").expect("valid key");
        let report = build(&secret).expect("builds");
        let der = hex::decode(&report.openssl_der_private_key_hex).expect("valid hex");

        assert_eq!(der.len(), 118);
        assert_eq!(&der[..2], &[0x30, 0x74]);
        assert_eq!(&der[2..5], &[0x02, 0x01, 0x01]);
        assert_eq!(&der[5..7], &[0x04, 0x20]);
        assert_eq!(
            &der[7..39],
            &[
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0,
                0, 0, 0, 1,
            ]
        );
        assert_eq!(
            &der[39..48],
            &[0xa0, 0x07, 0x06, 0x05, 0x2b, 0x81, 0x04, 0x00, 0x0a]
        );
        assert_eq!(&der[48..53], &[0xa1, 0x44, 0x03, 0x42, 0x00]);
        assert_eq!(
            &der[53..],
            &hex::decode(&report.public_key_uncompressed).unwrap()[..]
        );
    }

    #[test]
    fn accepts_short_and_prefixed_hex_keys() {
        assert_eq!(
            hex::encode(parse_secret("0x01").expect("valid key").secret_bytes()),
            "0000000000000000000000000000000000000000000000000000000000000001"
        );
    }

    #[test]
    fn rejects_non_hex_and_out_of_range_keys() {
        assert!(parse_secret("not hex").is_err());
        assert!(parse_secret("00").is_err());
        assert!(
            parse_secret("fffffffffffffffffffffffffffffffebaaedce6af48a03bbfd25e8cd0364141")
                .is_err()
        );
    }

    #[test]
    fn selftest_passes() {
        assert!(selftest().expect("runs"));
    }
}
