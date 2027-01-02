//! Bitcoin Tools Library
//! Common types and utilities for Bitcoin-related command-line tools.

pub mod create_tx;
pub mod descriptor_wallet;
pub mod error;
pub mod psbt_builder;
pub mod transaction_builder;
pub mod types;

// Re-exports
pub use bitcoin::{
    absolute, consensus, hashes, hashes::hex::FromHex, psbt, secp256k1, Address, Amount, Block,
    BlockHash, Network, OutPoint, PublicKey, Script, Sequence, Transaction, TxIn, TxOut, Txid,
    Witness,
};
pub use create_tx::{
    create_unsigned, create_unsigned_response, CreateTxOutput, CreateTxRequest, CreateTxResponse,
    CreateTxUtxo,
};
pub use descriptor_wallet::{
    DerivedDescriptorKey, DescriptorChain, DescriptorKind, FoundDescriptorKey, ParsedDescriptor,
    PublicWallet, PublicWalletEntry, DEFAULT_SCAN_LIMIT,
};
pub use error::{Error, Result};
pub use psbt_builder::{create_psbt, CreatePsbtOptions, CreatePsbtResponse};
pub use transaction_builder::{TransactionBuilder, UnsignedTransaction};
pub use types::*;
