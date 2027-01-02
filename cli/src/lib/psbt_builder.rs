//! Build unsigned Partially Signed Bitcoin Transactions (PSBTs, BIP174).
//!
//! The builder reuses [`crate::create_tx::create_unsigned`] for coin selection,
//! fee estimation and change handling, then wraps the transaction in a PSBT
//! with the per-input witness UTXO data and, when a public descriptor wallet is
//! supplied, BIP32 key-origin metadata derived from its descriptors.

use std::str::FromStr;

use base64::Engine as _;
use bitcoin::psbt::{Input as PsbtInput, Output as PsbtOutput, PartiallySignedTransaction};
use bitcoin::{Address, Network, OutPoint, ScriptBuf, Transaction, TxOut, Txid};

use crate::create_tx::{create_unsigned, CreateTxRequest, CreateTxUtxo};
use crate::descriptor_wallet::{DerivedDescriptorKey, DescriptorKind, PublicWallet};
use crate::error::{Error, Result};

/// Options controlling PSBT construction.
#[derive(Debug, Clone, Copy)]
pub struct CreatePsbtOptions<'a> {
    /// Optional public descriptor wallet used to attach key origins and to
    /// derive a change address when `change_index` is set.
    pub wallet: Option<&'a PublicWallet>,
    /// Index of the wallet entry to use for change derivation (default `0`).
    pub wallet_index: usize,
    /// Optional change address index derived from the selected wallet's change
    /// descriptor. Cannot be combined with an explicit `change_address`.
    pub change_index: Option<u32>,
    /// Highest receive/change index searched when matching input scripts to
    /// wallet descriptors (default [`crate::descriptor_wallet::DEFAULT_SCAN_LIMIT`]).
    pub scan_limit: u32,
}

impl Default for CreatePsbtOptions<'_> {
    fn default() -> Self {
        CreatePsbtOptions {
            wallet: None,
            wallet_index: 0,
            change_index: None,
            scan_limit: crate::descriptor_wallet::DEFAULT_SCAN_LIMIT,
        }
    }
}

/// The unsigned PSBT together with the transaction and fee details used to
/// build it.
#[derive(Debug, Clone)]
pub struct CreatePsbtResponse {
    /// The resulting BIP174 PSBT.
    pub psbt: PartiallySignedTransaction,
    /// The unsigned transaction as consensus hex.
    pub unsigned_transaction_hex: String,
    /// The PSBT encoded as standard Base64.
    pub psbt_base64: String,
    /// The PSBT encoded as hex.
    pub psbt_hex: String,
    /// The fee in satoshis.
    pub fee_satoshis: u64,
    /// The estimated virtual size of the signed transaction.
    pub virtual_size: usize,
    /// The effective fee rate in satoshis per virtual byte.
    pub fee_rate: f32,
    /// The change amount in satoshis, or zero when there is no change.
    pub change_satoshis: u64,
}

/// Builds an unsigned PSBT from a transaction request.
///
/// The request schema is the same as [`CreateTxRequest`] used by `create-tx`,
/// with an optional `previous_transaction_hex` on each UTXO to populate the
/// PSBT non-witness UTXO field.
///
/// When `options.wallet` is provided:
///
/// * input scripts are matched against the wallet's receive/change descriptors
///   within `options.scan_limit`, and matching BIP32 key-origin metadata is
///   added to the PSBT inputs;
/// * a matching change output receives its key-origin metadata;
/// * global xpubs are added to the PSBT; and
/// * if `options.change_index` is set, the change address is derived from the
///   selected wallet entry's change descriptor.
///
/// # Errors
///
/// Returns an error when the transaction cannot be built, when options conflict
/// (for example `change_index` without a wallet or together with an explicit
/// change address), when the wallet network does not match, when a supplied
/// previous transaction does not match its UTXO, or when descriptor derivation
/// fails.
pub fn create_psbt(
    request: &CreateTxRequest,
    network: Network,
    options: &CreatePsbtOptions<'_>,
) -> Result<CreatePsbtResponse> {
    if let Some(wallet) = options.wallet {
        wallet.validate_network(network)?;
    }

    let mut effective_request = request.clone();
    let mut derived_change_key: Option<DerivedDescriptorKey> = None;

    if let Some(change_index) = options.change_index {
        let wallet = options.wallet.ok_or_else(|| {
            Error::InvalidParameter("change_index requires a public wallet descriptor file".into())
        })?;
        if effective_request
            .change_address
            .as_deref()
            .is_some_and(|value| !value.trim().is_empty())
        {
            return Err(Error::InvalidParameter(
                "change_index cannot be combined with an explicit change_address".into(),
            ));
        }
        let derived = wallet.derive_change(options.wallet_index, change_index, network)?;
        effective_request.change_address = Some(derived.address.to_string());
        derived_change_key = Some(derived);
    }

    let change_script = match effective_request.change_address.as_deref() {
        Some(address) => Some(parse_address(address, network)?.script_pubkey()),
        None => None,
    };

    let built = create_unsigned(&effective_request, network)?;
    let mut psbt = PartiallySignedTransaction::from_unsigned_tx(built.tx.clone())?;

    if let Some(wallet) = options.wallet {
        add_global_xpubs(&mut psbt, wallet);
    }

    for (index, tx_input) in psbt.unsigned_tx.input.iter().enumerate() {
        let utxo = built
            .selected_utxos
            .iter()
            .find(|utxo| utxo.outpoint() == tx_input.previous_output)
            .ok_or_else(|| {
                Error::PsbtError(format!(
                    "selected UTXO for input {index} ({}) was not found",
                    tx_input.previous_output
                ))
            })?;

        psbt.inputs[index].witness_utxo = Some(TxOut {
            value: utxo.amount.to_sat(),
            script_pubkey: utxo.script_pubkey.clone(),
        });

        if let Some(previous_hex) =
            find_previous_transaction_hex(&effective_request.utxos, tx_input.previous_output)?
        {
            let previous_tx = decode_previous_transaction(
                previous_hex,
                tx_input.previous_output,
                utxo.amount.to_sat(),
                &utxo.script_pubkey,
            )?;
            psbt.inputs[index].non_witness_utxo = Some(previous_tx);
        }

        if let Some(wallet) = options.wallet {
            if let Some(found) =
                wallet.find_derived_by_script(&utxo.script_pubkey, network, options.scan_limit)?
            {
                apply_input_metadata(&mut psbt.inputs[index], &found.derived);
            }
        }
    }

    for (index, output) in psbt.unsigned_tx.output.iter().enumerate() {
        let is_change = change_script
            .as_ref()
            .is_some_and(|script| *script == output.script_pubkey);
        if !is_change {
            continue;
        }

        let key = if let Some(key) = &derived_change_key {
            Some(key.clone())
        } else if let Some(wallet) = options.wallet {
            wallet
                .find_derived_by_script(&output.script_pubkey, network, options.scan_limit)?
                .map(|found| found.derived)
        } else {
            None
        };

        if let Some(key) = key {
            apply_output_metadata(&mut psbt.outputs[index], &key);
        }
    }

    let serialized = psbt.serialize();
    Ok(CreatePsbtResponse {
        psbt,
        unsigned_transaction_hex: built.to_hex(),
        psbt_base64: base64::engine::general_purpose::STANDARD.encode(&serialized),
        psbt_hex: hex::encode(&serialized),
        fee_satoshis: built.fee.to_sat(),
        virtual_size: built.vsize,
        fee_rate: built.fee_rate,
        change_satoshis: built.change.to_sat(),
    })
}

fn add_global_xpubs(psbt: &mut PartiallySignedTransaction, wallet: &PublicWallet) {
    for entry in &wallet.entries {
        for descriptor in std::iter::once(&entry.receive).chain(entry.change.as_ref()) {
            if let Some(origin) = &descriptor.origin {
                psbt.xpub.insert(descriptor.xpub, origin.clone());
            }
        }
    }
}

fn apply_input_metadata(input: &mut PsbtInput, key: &DerivedDescriptorKey) {
    match key.kind {
        DescriptorKind::P2tr => {
            let (internal_key, _) = key.public_key.inner.x_only_public_key();
            input.tap_internal_key = Some(internal_key);
            if let Some(key_source) = &key.key_source {
                input
                    .tap_key_origins
                    .insert(internal_key, (Vec::new(), key_source.clone()));
            }
        }
        DescriptorKind::P2shP2wpkh => {
            if let Some(wpubkey_hash) = key.public_key.wpubkey_hash() {
                input.redeem_script = Some(ScriptBuf::new_v0_p2wpkh(&wpubkey_hash));
            }
            if let Some(key_source) = &key.key_source {
                input
                    .bip32_derivation
                    .insert(key.public_key.inner, key_source.clone());
            }
        }
        DescriptorKind::P2pkh | DescriptorKind::P2wpkh => {
            if let Some(key_source) = &key.key_source {
                input
                    .bip32_derivation
                    .insert(key.public_key.inner, key_source.clone());
            }
        }
    }
}

fn apply_output_metadata(output: &mut PsbtOutput, key: &DerivedDescriptorKey) {
    match key.kind {
        DescriptorKind::P2tr => {
            let (internal_key, _) = key.public_key.inner.x_only_public_key();
            output.tap_internal_key = Some(internal_key);
            if let Some(key_source) = &key.key_source {
                output
                    .tap_key_origins
                    .insert(internal_key, (Vec::new(), key_source.clone()));
            }
        }
        DescriptorKind::P2shP2wpkh => {
            if let Some(wpubkey_hash) = key.public_key.wpubkey_hash() {
                output.redeem_script = Some(ScriptBuf::new_v0_p2wpkh(&wpubkey_hash));
            }
            if let Some(key_source) = &key.key_source {
                output
                    .bip32_derivation
                    .insert(key.public_key.inner, key_source.clone());
            }
        }
        DescriptorKind::P2pkh | DescriptorKind::P2wpkh => {
            if let Some(key_source) = &key.key_source {
                output
                    .bip32_derivation
                    .insert(key.public_key.inner, key_source.clone());
            }
        }
    }
}

fn find_previous_transaction_hex(
    utxos: &[CreateTxUtxo],
    outpoint: OutPoint,
) -> Result<Option<&str>> {
    for utxo in utxos {
        let txid = Txid::from_str(&utxo.txid).map_err(|error| {
            Error::InvalidTransaction(format!("invalid txid '{}': {}", utxo.txid, error))
        })?;
        if txid == outpoint.txid && utxo.vout == outpoint.vout {
            return Ok(utxo.previous_transaction_hex.as_deref());
        }
    }
    Ok(None)
}

fn decode_previous_transaction(
    previous_transaction_hex: &str,
    outpoint: OutPoint,
    value_satoshis: u64,
    script_pubkey: &ScriptBuf,
) -> Result<Transaction> {
    let bytes = hex::decode(previous_transaction_hex).map_err(|error| {
        Error::PsbtError(format!(
            "invalid previous_transaction_hex for {outpoint}: {error}"
        ))
    })?;
    let transaction: Transaction =
        bitcoin::consensus::encode::deserialize(&bytes).map_err(|error| {
            Error::PsbtError(format!(
                "cannot deserialize previous transaction for {outpoint}: {error}"
            ))
        })?;
    if transaction.txid() != outpoint.txid {
        return Err(Error::PsbtError(format!(
            "previous transaction txid {} does not match UTXO txid {}",
            transaction.txid(),
            outpoint.txid
        )));
    }
    let output = transaction
        .output
        .get(outpoint.vout as usize)
        .ok_or_else(|| {
            Error::PsbtError(format!(
                "previous transaction has no output {} for UTXO {outpoint}",
                outpoint.vout
            ))
        })?;
    if output.value != value_satoshis || output.script_pubkey != *script_pubkey {
        return Err(Error::PsbtError(format!(
            "previous transaction output {} does not match UTXO value or scriptPubKey",
            outpoint.vout
        )));
    }
    Ok(transaction)
}

fn parse_address(value: &str, network: Network) -> Result<Address> {
    let mut address = Address::from_str(value)
        .map_err(|error| Error::InvalidAddress(format!("'{}': {}", value, error)))?
        .require_network(network)
        .map_err(|error| {
            Error::InvalidAddress(format!(
                "'{}' is not valid for {}: {}",
                value, network, error
            ))
        })?;
    address.network = network;
    Ok(address)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::create_tx::CreateTxOutput;
    use crate::descriptor_wallet::ParsedDescriptor;

    const XPUB: &str = "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V";
    const RECEIVE_DESC: &str = "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#afwvtk2s";
    const CHANGE_DESC: &str = "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/1/*)#vatdkr6g";
    const DESTINATION: &str = "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4";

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

    fn wallet() -> PublicWallet {
        PublicWallet::from_json_str(&wallet_json()).unwrap()
    }

    fn request_for(derived: &DerivedDescriptorKey) -> CreateTxRequest {
        CreateTxRequest {
            utxos: vec![CreateTxUtxo {
                txid: "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb".into(),
                vout: 0,
                amount: 100_000,
                script_pubkey: Some(hex::encode(derived.script_pubkey.as_bytes())),
                address: Some(derived.address.to_string()),
                previous_transaction_hex: None,
            }],
            outputs: vec![CreateTxOutput {
                address: DESTINATION.into(),
                amount: 50_000,
            }],
            change_address: None,
            fee_rate: 10.0,
            rbf: false,
            lock_time: None,
            version: 2,
            dust_limit: 546,
            min_change: 1_000,
            shuffle_inputs: false,
            shuffle_outputs: false,
            coin_selection: Default::default(),
        }
    }

    #[test]
    fn builds_psbt_with_wallet_key_origins_and_derived_change() {
        let wallet = wallet();
        let receive = wallet
            .entry(0)
            .unwrap()
            .receive
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let change = wallet.derive_change(0, 0, Network::Bitcoin).unwrap();
        let request = request_for(&receive);
        let options = CreatePsbtOptions {
            wallet: Some(&wallet),
            change_index: Some(0),
            ..Default::default()
        };

        let response = create_psbt(&request, Network::Bitcoin, &options).unwrap();

        assert!(response.psbt_base64.starts_with("cHNidP8"));
        assert_eq!(response.psbt_hex, hex::encode(response.psbt.serialize()));
        let decoded_base64 = base64::engine::general_purpose::STANDARD
            .decode(&response.psbt_base64)
            .unwrap();
        let decoded_psbt = PartiallySignedTransaction::deserialize(&decoded_base64).unwrap();
        assert_eq!(decoded_psbt, response.psbt);
        assert_eq!(response.change_satoshis, 48_590);

        let input = &response.psbt.inputs[0];
        let witness_utxo = input.witness_utxo.as_ref().unwrap();
        assert_eq!(witness_utxo.value, 100_000);
        assert_eq!(witness_utxo.script_pubkey, receive.script_pubkey);
        let (fingerprint, path) = input.bip32_derivation.values().next().unwrap();
        assert_eq!(fingerprint.to_string(), "73c5da0a");
        assert_eq!(path.to_string(), "m/84'/0'/0'/0/0");

        let change_index = response
            .psbt
            .unsigned_tx
            .output
            .iter()
            .position(|output| output.script_pubkey == change.script_pubkey)
            .expect("change output should exist");
        let change_output = &response.psbt.outputs[change_index];
        let (_, change_path) = change_output.bip32_derivation.values().next().unwrap();
        assert_eq!(change_path.to_string(), "m/84'/0'/0'/1/0");
        assert!(response.psbt.xpub.values().any(|(fp, path)| {
            fp.to_string() == "73c5da0a" && path.to_string() == "m/84'/0'/0'"
        }));
    }

    #[test]
    fn builds_psbt_without_wallet_from_explicit_change_address() {
        let receive = ParsedDescriptor::parse(RECEIVE_DESC)
            .unwrap()
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let mut request = request_for(&receive);
        request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());

        let response =
            create_psbt(&request, Network::Bitcoin, &CreatePsbtOptions::default()).unwrap();

        assert_eq!(response.psbt.unsigned_tx.input.len(), 1);
        assert_eq!(response.psbt.unsigned_tx.output.len(), 2);
        assert!(response.psbt.inputs[0].witness_utxo.is_some());
        assert!(response.psbt.inputs[0].bip32_derivation.is_empty());
        assert!(response.psbt.xpub.is_empty());
    }

    const CHANGE_DESC_ADDRESS: &str = "bc1q8c6fshw2dlwun7ekn9qwf37cu2rn755upcp6el";

    #[test]
    fn rejects_change_index_without_wallet() {
        let receive = ParsedDescriptor::parse(RECEIVE_DESC)
            .unwrap()
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let request = request_for(&receive);
        let options = CreatePsbtOptions {
            change_index: Some(0),
            ..Default::default()
        };

        let error = create_psbt(&request, Network::Bitcoin, &options).unwrap_err();

        assert!(error.to_string().contains("change_index requires"));
    }

    #[test]
    fn rejects_change_index_with_explicit_change_address() {
        let wallet = wallet();
        let receive = wallet
            .entry(0)
            .unwrap()
            .receive
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let mut request = request_for(&receive);
        request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());
        let options = CreatePsbtOptions {
            wallet: Some(&wallet),
            change_index: Some(0),
            ..Default::default()
        };

        let error = create_psbt(&request, Network::Bitcoin, &options).unwrap_err();

        assert!(error.to_string().contains("cannot be combined"));
    }

    #[test]
    fn attaches_p2sh_and_taproot_input_metadata() {
        let sh_descriptor = format!("sh(wpkh([73c5da0a/49'/0'/0']{XPUB}/0/*))");
        let tr_descriptor = format!("tr([73c5da0a/86'/0'/0']{XPUB}/0/*)");
        let sh_json = format!(
            r#"{{"network":"mainnet","wallets":[{{"descriptors":{{"receive":"{sh_descriptor}","change":"{sh_descriptor}"}}}}]}}"#
        );
        let tr_json = format!(
            r#"{{"network":"mainnet","wallets":[{{"descriptors":{{"receive":"{tr_descriptor}","change":"{tr_descriptor}"}}}}]}}"#
        );

        let sh_wallet = PublicWallet::from_json_str(&sh_json).unwrap();
        let sh_key = sh_wallet
            .entry(0)
            .unwrap()
            .receive
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let mut sh_request = request_for(&sh_key);
        sh_request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());
        let sh_response = create_psbt(
            &sh_request,
            Network::Bitcoin,
            &CreatePsbtOptions {
                wallet: Some(&sh_wallet),
                ..Default::default()
            },
        )
        .unwrap();
        assert!(sh_response.psbt.inputs[0].redeem_script.is_some());
        assert_eq!(sh_response.psbt.inputs[0].bip32_derivation.len(), 1);

        let tr_wallet = PublicWallet::from_json_str(&tr_json).unwrap();
        let tr_key = tr_wallet
            .entry(0)
            .unwrap()
            .receive
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let mut tr_request = request_for(&tr_key);
        tr_request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());
        let tr_response = create_psbt(
            &tr_request,
            Network::Bitcoin,
            &CreatePsbtOptions {
                wallet: Some(&tr_wallet),
                ..Default::default()
            },
        )
        .unwrap();
        let input = &tr_response.psbt.inputs[0];
        assert!(input.tap_internal_key.is_some());
        assert_eq!(input.tap_key_origins.len(), 1);
        assert!(input.bip32_derivation.is_empty());
    }

    #[test]
    fn validates_previous_transaction_and_sets_non_witness_utxo() {
        let receive = ParsedDescriptor::parse(RECEIVE_DESC)
            .unwrap()
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let previous = Transaction {
            version: 2,
            lock_time: bitcoin::absolute::LockTime::ZERO,
            input: Vec::new(),
            output: vec![TxOut {
                value: 100_000,
                script_pubkey: receive.script_pubkey.clone(),
            }],
        };
        let previous_hex = bitcoin::consensus::encode::serialize_hex(&previous);
        let mut request = request_for(&receive);
        request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());
        request.utxos[0].txid = previous.txid().to_string();
        request.utxos[0].previous_transaction_hex = Some(previous_hex);

        let response =
            create_psbt(&request, Network::Bitcoin, &CreatePsbtOptions::default()).unwrap();

        let non_witness = response.psbt.inputs[0]
            .non_witness_utxo
            .as_ref()
            .expect("non-witness UTXO should be set");
        assert_eq!(non_witness.txid(), previous.txid());
    }

    #[test]
    fn rejects_previous_transaction_mismatch() {
        let receive = ParsedDescriptor::parse(RECEIVE_DESC)
            .unwrap()
            .derive_at(0, Network::Bitcoin)
            .unwrap();
        let previous = Transaction {
            version: 2,
            lock_time: bitcoin::absolute::LockTime::ZERO,
            input: Vec::new(),
            output: vec![TxOut {
                value: 99_999,
                script_pubkey: receive.script_pubkey.clone(),
            }],
        };
        let mut request = request_for(&receive);
        request.change_address = Some(CHANGE_DESC_ADDRESS.to_string());
        request.utxos[0].txid = previous.txid().to_string();
        request.utxos[0].previous_transaction_hex =
            Some(bitcoin::consensus::encode::serialize_hex(&previous));

        let error =
            create_psbt(&request, Network::Bitcoin, &CreatePsbtOptions::default()).unwrap_err();

        assert!(error.to_string().contains("does not match"));
    }
}
