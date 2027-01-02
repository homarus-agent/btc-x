//! Build unsigned Bitcoin transactions from a JSON-friendly request.
//!
//! Both the `create-tx` CLI tool and the `btcx_api` HTTP server call
//! [`create_unsigned_response`], so they accept the same request schema:
//!
//! ```json
//! {
//!   "utxos": [
//!     {
//!       "txid": "<64 hex chars>",
//!       "vout": 0,
//!       "amount": 100000,
//!       "script_pubkey": "76a914...88ac"
//!     }
//!   ],
//!   "outputs": [
//!     { "address": "bc1q...", "amount": 50000 }
//!   ],
//!   "change_address": "bc1q...",
//!   "fee_rate": 2.0
//! }
//! ```

use std::collections::HashSet;
use std::str::FromStr;

use bitcoin::{Address, Amount, Network, ScriptBuf, Txid};
use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::transaction_builder::{TransactionBuilder, UnsignedTransaction};
use crate::types::{BtcNetwork, CoinSelectionStrategy};

fn default_fee_rate() -> f32 {
    1.0
}

fn default_version() -> i32 {
    2
}

fn default_dust_limit() -> u64 {
    546
}

fn default_min_change() -> u64 {
    1_000
}

fn default_true() -> bool {
    true
}

/// A previous output available for coin selection.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateTxUtxo {
    /// The transaction ID in hex.
    pub txid: String,
    /// The index of the output being spent.
    pub vout: u32,
    /// The amount in satoshis.
    pub amount: u64,
    /// The output script as hex. Required unless `address` is provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub script_pubkey: Option<String>,
    /// The output address. Used to derive the script when `script_pubkey` is
    /// omitted, and checked against it when both are provided.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub address: Option<String>,
    /// Optional hex-encoded raw previous transaction. When provided, the PSBT
    /// builder verifies it matches this UTXO and stores it as the input's
    /// non-witness UTXO (needed by some signers for legacy P2PKH inputs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_transaction_hex: Option<String>,
}

/// A destination output.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateTxOutput {
    /// The destination Bitcoin address.
    pub address: String,
    /// The amount in satoshis.
    pub amount: u64,
}

/// Request describing an unsigned transaction to create.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CreateTxRequest {
    /// UTXOs available for coin selection.
    pub utxos: Vec<CreateTxUtxo>,
    /// Outputs to create.
    pub outputs: Vec<CreateTxOutput>,
    /// Address that receives change. Required when the transaction has change.
    pub change_address: Option<String>,
    /// Fee rate in satoshis per virtual byte.
    pub fee_rate: f32,
    /// Coin selection strategy.
    pub coin_selection: CoinSelectionStrategy,
    /// Whether to signal replace-by-fee.
    pub rbf: bool,
    /// Optional transaction lock time.
    pub lock_time: Option<u32>,
    /// Transaction version.
    pub version: i32,
    /// Minimum value for a change output; smaller change is added to the fee.
    pub dust_limit: u64,
    /// Minimum change amount; smaller change is added to the fee.
    pub min_change: u64,
    /// Whether to shuffle inputs for privacy.
    pub shuffle_inputs: bool,
    /// Whether to shuffle outputs for privacy.
    pub shuffle_outputs: bool,
}

impl Default for CreateTxRequest {
    fn default() -> Self {
        CreateTxRequest {
            utxos: Vec::new(),
            outputs: Vec::new(),
            change_address: None,
            fee_rate: default_fee_rate(),
            coin_selection: CoinSelectionStrategy::default(),
            rbf: false,
            lock_time: None,
            version: default_version(),
            dust_limit: default_dust_limit(),
            min_change: default_min_change(),
            shuffle_inputs: default_true(),
            shuffle_outputs: default_true(),
        }
    }
}

/// Response containing the unsigned transaction and its fee details.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreateTxResponse {
    /// The raw unsigned transaction encoded as hex.
    pub tx_hex: String,
    /// The fee in satoshis.
    pub fee: u64,
    /// The estimated virtual size of the signed transaction.
    pub vsize: usize,
    /// The effective fee rate in satoshis per virtual byte.
    pub fee_rate: f32,
    /// The amount sent to the change address, or zero when there is no change.
    pub change: u64,
}

/// Build an unsigned transaction from a request.
///
/// # Errors
///
/// Returns an error when the request is empty, an output or UTXO is malformed
/// or belongs to another network, the same UTXO is used twice, the fee rate is
/// invalid, the UTXOs cannot cover the outputs and fee, or change must be
/// created without a change address.
pub fn create_unsigned(request: &CreateTxRequest, network: Network) -> Result<UnsignedTransaction> {
    if request.utxos.is_empty() {
        return Err(Error::InvalidTransaction(
            "at least one utxo is required".into(),
        ));
    }
    if request.outputs.is_empty() {
        return Err(Error::InvalidTransaction(
            "at least one output is required".into(),
        ));
    }

    let utxos = request
        .utxos
        .iter()
        .map(|utxo| resolve_utxo(utxo, network))
        .collect::<Result<Vec<_>>>()?;

    let mut seen_outpoints = HashSet::with_capacity(utxos.len());
    for utxo in &utxos {
        if !seen_outpoints.insert(utxo.outpoint()) {
            return Err(Error::InvalidTransaction(format!(
                "duplicate utxo {}:{}",
                utxo.txid, utxo.vout
            )));
        }
    }

    let config = crate::types::TxBuilderConfig {
        network: BtcNetwork::from(network),
        fee_rate: request.fee_rate,
        dust_limit: request.dust_limit,
        rbf: request.rbf,
        min_change: Amount::from_sat(request.min_change),
        coin_selection: request.coin_selection,
        shuffle_inputs: request.shuffle_inputs,
        shuffle_outputs: request.shuffle_outputs,
        ..Default::default()
    };

    let mut builder = TransactionBuilder::new(BtcNetwork::from(network))
        .with_config(config)
        .with_utxos(utxos);
    builder.set_version(request.version);
    if let Some(lock_time) = request.lock_time {
        builder.set_lock_time(lock_time);
    }
    if let Some(change_address) = &request.change_address {
        let address = parse_address(change_address, network)?;
        builder.set_change_address(address);
    }
    for output in &request.outputs {
        let address = parse_address(&output.address, network)?;
        builder.add_output(address, Amount::from_sat(output.amount));
    }

    builder.build_unsigned()
}

/// Build an unsigned transaction and wrap it in a response object.
///
/// # Errors
///
/// See [`create_unsigned`].
pub fn create_unsigned_response(
    request: &CreateTxRequest,
    network: Network,
) -> Result<CreateTxResponse> {
    let built = create_unsigned(request, network)?;
    Ok(CreateTxResponse {
        tx_hex: built.to_hex(),
        fee: built.fee.to_sat(),
        vsize: built.vsize,
        fee_rate: built.fee_rate,
        change: built.change.to_sat(),
    })
}

fn resolve_utxo(utxo: &CreateTxUtxo, network: Network) -> Result<crate::types::Utxo> {
    let txid = Txid::from_str(&utxo.txid)
        .map_err(|e| Error::InvalidTransaction(format!("invalid txid '{}': {}", utxo.txid, e)))?;
    if utxo.amount > Amount::MAX_MONEY.to_sat() {
        return Err(Error::InvalidTransaction(format!(
            "utxo {}:{} amount exceeds the maximum money supply",
            utxo.txid, utxo.vout
        )));
    }

    let script_pubkey = match (&utxo.script_pubkey, &utxo.address) {
        (Some(hex), address) => {
            let bytes = hex_decode(hex).map_err(|e| {
                Error::InvalidTransaction(format!(
                    "utxo {}:{} has invalid script_pubkey: {}",
                    utxo.txid, utxo.vout, e
                ))
            })?;
            let script = ScriptBuf::from(bytes);
            if let Some(address) = address {
                let parsed = parse_address(address, network)?;
                if parsed.script_pubkey() != script {
                    return Err(Error::InvalidTransaction(format!(
                        "utxo {}:{} script_pubkey does not match address",
                        utxo.txid, utxo.vout
                    )));
                }
            }
            script
        }
        (None, Some(address)) => parse_address(address, network)?.script_pubkey(),
        (None, None) => {
            return Err(Error::InvalidTransaction(format!(
                "utxo {}:{} requires script_pubkey or address",
                utxo.txid, utxo.vout
            )))
        }
    };

    Ok(crate::types::Utxo::new(
        txid,
        utxo.vout,
        Amount::from_sat(utxo.amount),
        script_pubkey,
        utxo.address.clone(),
    ))
}

fn parse_address(value: &str, network: Network) -> Result<Address> {
    let mut address = Address::from_str(value)
        .map_err(|e| Error::InvalidAddress(format!("'{}': {}", value, e)))?
        .require_network(network)
        .map_err(|e| {
            Error::InvalidAddress(format!("'{}' is not valid for {}: {}", value, network, e))
        })?;
    // Parsed legacy and tb addresses carry the testnet family network; align it
    // with the requested network (testnet, signet or regtest) for comparisons.
    address.network = network;
    Ok(address)
}

fn hex_decode(value: &str) -> std::result::Result<Vec<u8>, hex::FromHexError> {
    hex::decode(value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::CoinSelectionStrategy;

    const ADDRESS: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";
    const ADDRESS_2: &str = "1BvBMSEYstWetqTFn5Au4m4GFg7xJaNVN2";
    const SCRIPT_PUBKEY: &str = "76a91462e907b15cbf27d5425399ebf6f0fb50ebb88f1888ac";

    fn request() -> CreateTxRequest {
        CreateTxRequest {
            utxos: vec![CreateTxUtxo {
                txid: "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb".into(),
                vout: 0,
                amount: 100_000,
                script_pubkey: Some(SCRIPT_PUBKEY.into()),
                address: Some(ADDRESS.into()),
                previous_transaction_hex: None,
            }],
            outputs: vec![CreateTxOutput {
                address: ADDRESS.into(),
                amount: 50_000,
            }],
            change_address: Some(ADDRESS.into()),
            fee_rate: 10.0,
            coin_selection: CoinSelectionStrategy::LargestFirst,
            shuffle_inputs: false,
            shuffle_outputs: false,
            ..Default::default()
        }
    }

    #[test]
    fn builds_transaction_with_change() {
        let response = create_unsigned_response(&request(), Network::Bitcoin).unwrap();

        assert_eq!(response.fee, 2_260);
        assert_eq!(response.change, 47_740);
        assert_eq!(response.vsize, 226);
        assert!(response.tx_hex.starts_with("02000000"));
        assert_eq!(response.tx_hex.len() % 2, 0);
    }

    #[test]
    fn derives_script_from_address() {
        let expected = create_unsigned_response(&request(), Network::Bitcoin).unwrap();
        let mut request = request();
        request.utxos[0].script_pubkey = None;

        let response = create_unsigned_response(&request, Network::Bitcoin).unwrap();

        assert_eq!(response.tx_hex, expected.tx_hex);
    }

    #[test]
    fn rejects_empty_utxos() {
        let mut request = request();
        request.utxos.clear();

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("at least one utxo"));
    }

    #[test]
    fn rejects_utxo_without_script_or_address() {
        let mut request = request();
        request.utxos[0].script_pubkey = None;
        request.utxos[0].address = None;

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err
            .to_string()
            .contains("requires script_pubkey or address"));
    }

    #[test]
    fn rejects_script_that_does_not_match_address() {
        let mut request = request();
        request.utxos[0].address = Some(ADDRESS_2.into());

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("does not match"));
    }

    #[test]
    fn rejects_duplicate_utxos() {
        let mut request = request();
        request.utxos.push(request.utxos[0].clone());

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("duplicate utxo"));
    }

    #[test]
    fn rejects_address_for_another_network() {
        let mut request = request();
        request.outputs[0].address = "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx".into();

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("not valid for bitcoin"));
    }

    #[test]
    fn rejects_insufficient_funds() {
        let mut request = request();
        request.outputs[0].amount = 100_000;

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(matches!(err, Error::InsufficientFunds));
    }

    #[test]
    fn rejects_missing_change_address() {
        let mut request = request();
        request.change_address = None;

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("change address"));
    }

    #[test]
    fn rejects_invalid_fee_rate() {
        let mut request = request();
        request.fee_rate = 0.0;

        let err = create_unsigned(&request, Network::Bitcoin).unwrap_err();

        assert!(err.to_string().contains("fee rate"));
    }

    #[test]
    fn accepts_utxo_amounts_at_the_maximum() {
        let mut request = request();
        request.utxos[0].amount = Amount::MAX_MONEY.to_sat();
        request.outputs[0].amount = 1;

        let response = create_unsigned_response(&request, Network::Bitcoin).unwrap();

        assert!(response.fee > 0);
    }
}
