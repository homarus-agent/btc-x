//! Brain wallet key derivation.
//!
//! # Warning
//! Brain wallets derive keys straight from a passphrase. Anyone who guesses the
//! passphrase owns the coins, so this exists for education and research only.

use bitcoin::secp256k1::{Secp256k1, SecretKey};
use bitcoin::PublicKey;
use sha2::{Digest, Sha256};

use crate::address::{p2pkh_address_on, wif_uncompressed_on};
use crate::error::{GenError, Result};
use crate::network::Network;
use crate::report::BrainWalletReport;

/// Human readable description attached to every brain wallet report.
pub const ADDRESS_TYPE: &str =
    "Brain wallet (SHA-256 passphrase, uncompressed pubkey, Legacy P2PKH)";

/// Warning attached to every brain wallet report.
pub const WARNING: &str = "Brain wallet (WARNING: Highly insecure, for educational purposes only)";

/// Derives a brain wallet from `passphrase`.
///
/// The private key is the SHA-256 digest of the passphrase; the address is the
/// P2PKH address of the matching *uncompressed* public key and the WIF is
/// therefore an uncompressed key (it starts with `5`).
///
/// # Errors
/// Returns [`GenError::InvalidKey`] when the digest is not a valid secp256k1
/// secret, which only happens for a vanishingly small fraction of passphrases.
pub fn derive(passphrase: &str) -> Result<BrainWalletReport> {
    derive_on(passphrase, Network::Mainnet)
}

/// Derives a brain wallet from `passphrase` for `network`.
///
/// # Errors
/// Returns [`GenError::InvalidKey`] when the digest is not a valid secp256k1
/// secret, which only happens for a vanishingly small fraction of passphrases.
pub fn derive_on(passphrase: &str, network: Network) -> Result<BrainWalletReport> {
    let digest = Sha256::digest(passphrase.as_bytes());
    let secret = SecretKey::from_slice(&digest).map_err(|e| GenError::InvalidKey(e.to_string()))?;

    let secp = Secp256k1::new();
    let public = PublicKey::new_uncompressed(secret.public_key(&secp));
    let uncompressed = public.inner.serialize_uncompressed();

    Ok(BrainWalletReport {
        script_type: ADDRESS_TYPE,
        description: WARNING,
        address: p2pkh_address_on(&public, network)?.to_string(),
        public_key: hex::encode(uncompressed),
        private_key: hex::encode(digest),
        private_key_wif: wif_uncompressed_on(&secret, network)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_the_reference_wallet_for_the_passphrase_testpass() {
        let wallet = derive("testpass").expect("derives");

        assert_eq!(wallet.address, "1BQt63DNaneCnDqX8iJt2YyLmouZcs1wx9");
        assert_eq!(
            wallet.private_key_wif,
            "5Hy1tnNFwueXt52s5rkDPHacgmybDsvoQ7T3gAhrQY1irmx89dJ"
        );
        assert_eq!(
            wallet.private_key,
            "13d249f2cb4127b40cfa757866850278793f814ded3c587fe5889e889a7a9f6c"
        );
        assert!(wallet.public_key.starts_with("04"));
        assert_eq!(wallet.public_key.len(), 130);
    }
}
