//! Bitcoin network selection shared by the generation tools.

use std::fmt;
use std::str::FromStr;

use crate::keys::KeyVersion;

/// Supported Bitcoin networks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Network {
    /// Bitcoin mainnet (the default).
    #[default]
    Mainnet,
    /// Bitcoin testnet.
    Testnet,
    /// Bitcoin signet.
    Signet,
    /// Bitcoin regtest.
    Regtest,
}

impl Network {
    /// Human readable list of the accepted values for error messages.
    pub const CHOICES: &'static str = "mainnet, testnet, signet, regtest";

    /// Parses a network name, accepting a few common aliases.
    pub fn from_name(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mainnet" | "main" | "bitcoin" | "btc" => Some(Self::Mainnet),
            "testnet" | "testnet3" | "testnet4" | "test" => Some(Self::Testnet),
            "signet" => Some(Self::Signet),
            "regtest" | "reg" => Some(Self::Regtest),
            _ => None,
        }
    }

    /// The canonical network name.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mainnet => "mainnet",
            Self::Testnet => "testnet",
            Self::Signet => "signet",
            Self::Regtest => "regtest",
        }
    }

    /// Whether this is Bitcoin mainnet.
    pub const fn is_mainnet(self) -> bool {
        matches!(self, Self::Mainnet)
    }

    /// BIP44 coin type: `0` on mainnet, `1` on all test networks.
    pub const fn coin_type(self) -> u32 {
        if self.is_mainnet() {
            0
        } else {
            1
        }
    }

    /// Maps to the `bitcoin` crate's network type.
    pub const fn bitcoin(self) -> bitcoin::Network {
        match self {
            Self::Mainnet => bitcoin::Network::Bitcoin,
            Self::Testnet => bitcoin::Network::Testnet,
            Self::Signet => bitcoin::Network::Signet,
            Self::Regtest => bitcoin::Network::Regtest,
        }
    }

    /// Maps a mainnet SLIP-132 key version to its testnet counterpart.
    pub const fn key_version(self, mainnet_version: KeyVersion) -> KeyVersion {
        if self.is_mainnet() {
            mainnet_version
        } else {
            match mainnet_version {
                KeyVersion::Xpub => KeyVersion::Tpub,
                KeyVersion::Ypub => KeyVersion::Upub,
                KeyVersion::Zpub => KeyVersion::Vpub,
                other => other,
            }
        }
    }
}

impl FromStr for Network {
    type Err = String;

    fn from_str(value: &str) -> Result<Self, Self::Err> {
        Self::from_name(value)
            .ok_or_else(|| format!("invalid choice: '{value}' (choose from {})", Self::CHOICES))
    }
}

impl fmt::Display for Network {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_every_supported_network() {
        assert_eq!(Network::from_name("mainnet"), Some(Network::Mainnet));
        assert_eq!(Network::from_name("testnet"), Some(Network::Testnet));
        assert_eq!(Network::from_name("signet"), Some(Network::Signet));
        assert_eq!(Network::from_name("regtest"), Some(Network::Regtest));
        assert_eq!(Network::from_name("bogus"), None);
    }

    #[test]
    fn coin_type_and_key_versions_follow_network() {
        assert_eq!(Network::Mainnet.coin_type(), 0);
        assert_eq!(Network::Testnet.coin_type(), 1);
        assert_eq!(Network::Signet.coin_type(), 1);
        assert_eq!(Network::Regtest.coin_type(), 1);
        assert_eq!(
            Network::Testnet.key_version(KeyVersion::Zpub),
            KeyVersion::Vpub
        );
        assert_eq!(
            Network::Mainnet.key_version(KeyVersion::Zpub),
            KeyVersion::Zpub
        );
    }
}
