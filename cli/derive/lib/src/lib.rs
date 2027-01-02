//! Shared building blocks for the `btcx` generation tools.
//!
//! Every binary in `gen/` is a thin wrapper around this crate: it names the
//! derivation programme it implements (see [`spec`]) and prints the JSON report
//! the matching Python script produces.

pub mod address;
pub mod bitcoin_core_descriptors;
pub mod brain_wallet;
pub mod cli;
pub mod descriptor;
pub mod error;
pub mod json;
pub mod keygen_01;
pub mod keys;
pub mod mnemonic;
pub mod network;
pub mod report;
pub mod spec;
pub mod template;
pub mod wallets;

pub use address::{wif_compressed, wif_uncompressed, AddressScheme};
pub use bitcoin_core_descriptors::{
    generate as generate_bitcoin_core_descriptors, run as run_bitcoin_core_descriptors,
    BitcoinCoreDescriptor,
};
pub use descriptor::{
    descriptor_checksum, generate as generate_descriptors, run as run_descriptors, with_checksum,
    DescriptorEntry, DescriptorOptions, DescriptorReport, DescriptorSet,
};
pub use error::{GenError, Result};
pub use keys::{ExtendedKey, KeyVersion, PathElement};
pub use network::Network;
pub use report::{
    AddressRecord, BrainWalletReport, DerivationReport, GeneratedMnemonicReport, TemplateAddress,
    TemplateGroup, TemplateReport, V01KeyReport,
};
pub use spec::DerivationSpec;
pub use wallets::{parse_args as parse_wallet_args, run as run_wallets, WalletOptions};
