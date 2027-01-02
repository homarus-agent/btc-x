//! Transaction builder for creating unsigned Bitcoin transactions.
//!
//! The builder performs coin selection, fee estimation, and change handling.
//! It is shared by the `create-tx` CLI tool and the `btcx_api` HTTP server.

use std::cmp::Reverse;

use bitcoin::{
    absolute, Address, Amount, Network, OutPoint, Script, ScriptBuf, Sequence, Transaction, TxIn,
    TxOut, Witness,
};
use rand::seq::SliceRandom;

use crate::error::{Error, Result};
use crate::types::{BtcNetwork, CoinSelectionStrategy, OutputTarget, TxBuilderConfig, Utxo};

/// An unsigned transaction plus the metadata used to create it.
#[derive(Debug, Clone)]
pub struct UnsignedTransaction {
    /// The unsigned transaction.
    pub tx: Transaction,
    /// The fee in satoshis.
    pub fee: Amount,
    /// The estimated virtual size of the signed transaction.
    pub vsize: usize,
    /// The effective fee rate in satoshis per virtual byte.
    pub fee_rate: f32,
    /// The amount sent to the change address, or zero when there is no change.
    pub change: Amount,
    /// The UTXOs selected for the transaction.
    pub selected_utxos: Vec<Utxo>,
}

impl UnsignedTransaction {
    /// Return the transaction as hex-encoded consensus bytes.
    pub fn to_hex(&self) -> String {
        bitcoin::consensus::encode::serialize_hex(&self.tx)
    }
}

/// A destination output with its parsed script.
struct ResolvedOutput {
    script_pubkey: ScriptBuf,
    amount: u64,
}

/// Builds unsigned Bitcoin transactions from a set of UTXOs and outputs.
pub struct TransactionBuilder {
    config: TxBuilderConfig,
    utxos: Vec<Utxo>,
    outputs: Vec<OutputTarget>,
    change_address: Option<Address>,
    lock_time: Option<u32>,
    version: i32,
}

impl TransactionBuilder {
    /// Create a new builder for the given network.
    pub fn new(network: BtcNetwork) -> Self {
        TransactionBuilder {
            config: TxBuilderConfig {
                network,
                ..Default::default()
            },
            utxos: Vec::new(),
            outputs: Vec::new(),
            change_address: None,
            lock_time: None,
            version: 2,
        }
    }

    /// Replace the builder configuration.
    pub fn with_config(mut self, config: TxBuilderConfig) -> Self {
        self.config = config;
        self
    }

    /// Set the UTXOs available for coin selection.
    pub fn with_utxos(mut self, utxos: Vec<Utxo>) -> Self {
        self.utxos = utxos;
        self
    }

    /// Add an output to the transaction.
    pub fn add_output(&mut self, address: Address, amount: Amount) -> &mut Self {
        self.outputs
            .push(OutputTarget::new(address.to_string(), amount));
        self
    }

    /// Add multiple outputs to the transaction.
    pub fn add_outputs(&mut self, outputs: Vec<OutputTarget>) -> &mut Self {
        self.outputs.extend(outputs);
        self
    }

    /// Set the address that receives change.
    pub fn set_change_address(&mut self, address: Address) -> &mut Self {
        self.change_address = Some(address);
        self
    }

    /// Set the transaction lock time.
    pub fn set_lock_time(&mut self, lock_time: u32) -> &mut Self {
        self.lock_time = Some(lock_time);
        self
    }

    /// Set the transaction version.
    pub fn set_version(&mut self, version: i32) -> &mut Self {
        self.version = version;
        self
    }

    /// Build an unsigned transaction.
    ///
    /// # Errors
    ///
    /// Returns an error when no outputs or spendable UTXOs are available, when
    /// the fee rate is invalid, when an address belongs to another network,
    /// when the selected UTXOs cannot cover the outputs and fee, or when
    /// change must be created but no change address was provided.
    pub fn build_unsigned(&self) -> Result<UnsignedTransaction> {
        if self.outputs.is_empty() {
            return Err(Error::InvalidTransaction(
                "at least one output is required".into(),
            ));
        }
        if !self.config.fee_rate.is_finite() || self.config.fee_rate <= 0.0 {
            return Err(Error::InvalidParameter(format!(
                "fee rate must be a positive number, got {}",
                self.config.fee_rate
            )));
        }

        let network: Network = self.config.network.into();
        let outputs = self.resolve_outputs(network)?;
        let total_output = outputs.iter().try_fold(0u64, |total, output| {
            total
                .checked_add(output.amount)
                .ok_or_else(|| Error::InvalidTransaction("output total overflows".into()))
        })?;
        if total_output > Amount::MAX_MONEY.to_sat() {
            return Err(Error::InvalidTransaction(
                "output total exceeds the maximum money supply".into(),
            ));
        }

        let change_address = match &self.change_address {
            Some(address) => {
                if address.network != network {
                    return Err(Error::InvalidAddress(format!(
                        "change address '{}' is not valid for {}",
                        address, network
                    )));
                }
                Some(address.clone())
            }
            None => None,
        };
        let change_script = change_address
            .as_ref()
            .map(|address| address.script_pubkey());

        let output_scripts: Vec<ScriptBuf> = outputs
            .iter()
            .map(|output| output.script_pubkey.clone())
            .collect();
        let selected_utxos = self.select_utxos(total_output, &output_scripts)?;
        let total_input = selected_utxos.iter().try_fold(0u64, |total, utxo| {
            total
                .checked_add(utxo.amount.to_sat())
                .ok_or_else(|| Error::InvalidTransaction("input total overflows".into()))
        })?;

        let (fee, change, final_scripts) =
            self.plan_fee_and_change(&selected_utxos, &outputs, change_script.as_ref())?;
        let vsize = estimate_vsize(&selected_utxos, &final_scripts);

        debug_assert_eq!(total_input, total_output + fee + change);

        let lock_time = self.lock_time.unwrap_or(0);
        let sequence = if self.config.rbf {
            Sequence(self.config.rbf_sequence)
        } else if lock_time != 0 {
            Sequence(0xFFFF_FFFE)
        } else {
            Sequence::MAX
        };

        let mut inputs: Vec<TxIn> = selected_utxos
            .iter()
            .map(|utxo| TxIn {
                previous_output: OutPoint::new(utxo.txid, utxo.vout),
                script_sig: ScriptBuf::new(),
                sequence,
                witness: Witness::new(),
            })
            .collect();

        let mut tx_outputs: Vec<TxOut> = outputs
            .iter()
            .map(|output| TxOut {
                value: output.amount,
                script_pubkey: output.script_pubkey.clone(),
            })
            .collect();
        if let Some(change_script) = change_script {
            if change > 0 {
                tx_outputs.push(TxOut {
                    value: change,
                    script_pubkey: change_script,
                });
            }
        }

        if self.config.shuffle_inputs {
            inputs.shuffle(&mut rand::thread_rng());
        }
        if self.config.shuffle_outputs {
            tx_outputs.shuffle(&mut rand::thread_rng());
        }

        let tx = Transaction {
            version: self.version,
            lock_time: absolute::LockTime::from_consensus(lock_time),
            input: inputs,
            output: tx_outputs,
        };
        let fee_amount = Amount::from_sat(fee);
        let effective_fee_rate = if vsize == 0 {
            0.0
        } else {
            fee as f32 / vsize as f32
        };

        Ok(UnsignedTransaction {
            tx,
            fee: fee_amount,
            vsize,
            fee_rate: effective_fee_rate,
            change: Amount::from_sat(change),
            selected_utxos,
        })
    }

    fn resolve_outputs(&self, network: Network) -> Result<Vec<ResolvedOutput>> {
        self.outputs
            .iter()
            .map(|output| {
                let address = parse_address(&output.address, network)?;
                Ok(ResolvedOutput {
                    script_pubkey: address.script_pubkey(),
                    amount: output.amount.to_sat(),
                })
            })
            .collect()
    }

    fn select_utxos(&self, target: u64, output_scripts: &[ScriptBuf]) -> Result<Vec<Utxo>> {
        let mut candidates: Vec<Utxo> = self
            .utxos
            .iter()
            .filter(|utxo| utxo.spendable)
            .cloned()
            .collect();
        if candidates.is_empty() {
            return Err(Error::InsufficientFunds);
        }

        match self.config.coin_selection {
            CoinSelectionStrategy::SmallestFirst => {
                candidates.sort_by_key(|utxo| utxo.amount);
                self.select_greedy(&candidates, target, output_scripts)
            }
            CoinSelectionStrategy::LargestFirst => {
                candidates.sort_by_key(|utxo| Reverse(utxo.amount));
                self.select_greedy(&candidates, target, output_scripts)
            }
            CoinSelectionStrategy::Random => {
                candidates.shuffle(&mut rand::thread_rng());
                self.select_greedy(&candidates, target, output_scripts)
            }
            CoinSelectionStrategy::BranchAndBound => {
                match self.select_branch_and_bound(&candidates, target, output_scripts) {
                    Some(selection) => Ok(selection),
                    None => {
                        candidates.sort_by_key(|utxo| Reverse(utxo.amount));
                        self.select_greedy(&candidates, target, output_scripts)
                    }
                }
            }
        }
    }

    fn select_greedy(
        &self,
        candidates: &[Utxo],
        target: u64,
        output_scripts: &[ScriptBuf],
    ) -> Result<Vec<Utxo>> {
        let mut selected = Vec::new();
        let mut total = 0u64;

        for utxo in candidates {
            selected.push(utxo.clone());
            total = total
                .checked_add(utxo.amount.to_sat())
                .ok_or(Error::InsufficientFunds)?;
            let fee = fee_for_vsize(
                estimate_vsize(&selected, output_scripts),
                self.config.fee_rate,
            )?;
            if total >= target.checked_add(fee).ok_or(Error::InsufficientFunds)? {
                return Ok(selected);
            }
        }

        Err(Error::InsufficientFunds)
    }

    fn select_branch_and_bound(
        &self,
        candidates: &[Utxo],
        target: u64,
        output_scripts: &[ScriptBuf],
    ) -> Option<Vec<Utxo>> {
        // Keep the search bounded; fall back to greedy selection when the
        // wallet has many UTXOs.
        let mut pool = candidates.to_vec();
        pool.sort_by_key(|utxo| Reverse(utxo.amount));
        pool.truncate(16);

        let mut search = BnbSearch {
            candidates: &pool,
            target,
            output_scripts,
            fee_rate: self.config.fee_rate,
            best: None,
            nodes: 0,
        };
        search.search(0, &mut Vec::new(), 0);

        search.best.map(|(_, selection)| selection)
    }

    fn plan_fee_and_change(
        &self,
        selected: &[Utxo],
        outputs: &[ResolvedOutput],
        change_script: Option<&ScriptBuf>,
    ) -> Result<(u64, u64, Vec<ScriptBuf>)> {
        let total_input = selected.iter().try_fold(0u64, |total, utxo| {
            total
                .checked_add(utxo.amount.to_sat())
                .ok_or_else(|| Error::InvalidTransaction("input total overflows".into()))
        })?;
        let total_output = outputs.iter().try_fold(0u64, |total, output| {
            total
                .checked_add(output.amount)
                .ok_or_else(|| Error::InvalidTransaction("output total overflows".into()))
        })?;

        let base_scripts: Vec<ScriptBuf> = outputs
            .iter()
            .map(|output| output.script_pubkey.clone())
            .collect();
        let without_change_vsize = estimate_vsize(selected, &base_scripts);
        let without_change_fee = fee_for_vsize(without_change_vsize, self.config.fee_rate)?;
        let required = total_output
            .checked_add(without_change_fee)
            .ok_or(Error::InsufficientFunds)?;
        if total_input < required {
            return Err(Error::InsufficientFunds);
        }

        let excess = total_input - required;
        let threshold = self.config.min_change.to_sat().max(self.config.dust_limit);

        let Some(change_script) = change_script else {
            if excess >= threshold {
                return Err(Error::ConfigError(
                    "change address is required when the transaction has change".into(),
                ));
            }
            return Ok((total_input - total_output, 0, base_scripts));
        };

        let mut with_change_scripts = base_scripts.clone();
        with_change_scripts.push(change_script.clone());
        let with_change_vsize = estimate_vsize(selected, &with_change_scripts);
        let with_change_fee = fee_for_vsize(with_change_vsize, self.config.fee_rate)?;

        if let Some(required) = total_output.checked_add(with_change_fee) {
            if total_input >= required {
                let change = total_input - required;
                if change >= threshold {
                    return Ok((with_change_fee, change, with_change_scripts));
                }
            }
        }

        // The change would be dust, so add it to the fee instead.
        Ok((total_input - total_output, 0, base_scripts))
    }
}

fn parse_address(value: &str, network: Network) -> Result<Address> {
    use std::str::FromStr;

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

struct BnbSearch<'a> {
    candidates: &'a [Utxo],
    target: u64,
    output_scripts: &'a [ScriptBuf],
    fee_rate: f32,
    best: Option<(u64, Vec<Utxo>)>,
    nodes: usize,
}

impl BnbSearch<'_> {
    fn search(&mut self, index: usize, selected: &mut Vec<Utxo>, total: u64) {
        if self.nodes >= 100_000 || index > self.candidates.len() {
            return;
        }
        self.nodes += 1;

        if total >= self.target {
            if let Ok(fee) =
                fee_for_vsize(estimate_vsize(selected, self.output_scripts), self.fee_rate)
            {
                if let Some(required) = self.target.checked_add(fee) {
                    if total >= required {
                        let excess = total - required;
                        if self
                            .best
                            .as_ref()
                            .is_none_or(|(best_excess, _)| excess < *best_excess)
                        {
                            self.best = Some((excess, selected.clone()));
                        }
                        if excess == 0 {
                            return;
                        }
                    }
                }
            }
        }

        for i in index..self.candidates.len() {
            let amount = self.candidates[i].amount.to_sat();
            let Some(new_total) = total.checked_add(amount) else {
                continue;
            };
            selected.push(self.candidates[i].clone());
            self.search(i + 1, selected, new_total);
            selected.pop();

            if self.best.as_ref().is_some_and(|(excess, _)| *excess == 0) {
                return;
            }
        }
    }
}

fn fee_for_vsize(vsize: usize, fee_rate: f32) -> Result<u64> {
    let fee = (vsize as f64 * fee_rate as f64).ceil();
    if !fee.is_finite() || fee < 0.0 || fee > u64::MAX as f64 {
        return Err(Error::InvalidParameter(format!(
            "invalid fee rate: {}",
            fee_rate
        )));
    }
    Ok(fee as u64)
}

fn estimate_vsize(inputs: &[Utxo], outputs: &[ScriptBuf]) -> usize {
    let mut weight = (4 + 4 + varint_len(inputs.len()) + varint_len(outputs.len())) * 4;

    for utxo in inputs {
        weight += input_weight(&utxo.script_pubkey);
    }
    if inputs
        .iter()
        .any(|utxo| utxo.script_pubkey.is_witness_program())
    {
        weight += 2; // segwit marker and flag
    }
    for script in outputs {
        weight += output_weight(script);
    }

    weight.div_ceil(4) as usize
}

fn varint_len(value: usize) -> u64 {
    match value {
        0..=0xFC => 1,
        0xFD..=0xFFFF => 3,
        0x1_0000..=0xFFFF_FFFF => 5,
        _ => 9,
    }
}

fn input_weight(script: &Script) -> u64 {
    if script.is_p2pkh() {
        148 * 4
    } else if script.is_v0_p2wpkh() {
        41 * 4 + 108
    } else if script.is_p2sh() {
        64 * 4 + 108
    } else if script.is_v1_p2tr() {
        41 * 4 + 66
    } else if script.is_v0_p2wsh() {
        41 * 4 + 110
    } else {
        148 * 4
    }
}

fn output_weight(script: &Script) -> u64 {
    (8 + varint_len(script.len()) + script.len() as u64) * 4
}

#[cfg(test)]
mod tests {
    use std::str::FromStr;

    use super::*;
    use crate::types::BtcNetwork;

    const TEST_ADDRESS: &str = "1A1zP1eP5QGefi2DMPTfTL5SLmv7DivfNa";

    fn address() -> Address {
        Address::from_str(TEST_ADDRESS).unwrap().assume_checked()
    }

    fn utxo(amount: u64) -> Utxo {
        Utxo::new(
            bitcoin::Txid::from_str(
                "3832f861eb0fd967fd079da2ee90e415d295dbc81bfb895b73a220aa689c89eb",
            )
            .unwrap(),
            0,
            Amount::from_sat(amount),
            address().script_pubkey(),
            Some(TEST_ADDRESS.to_string()),
        )
    }

    fn config() -> TxBuilderConfig {
        TxBuilderConfig {
            network: BtcNetwork::Bitcoin,
            fee_rate: 10.0,
            coin_selection: CoinSelectionStrategy::LargestFirst,
            shuffle_inputs: false,
            shuffle_outputs: false,
            ..Default::default()
        }
    }

    fn builder(utxos: Vec<Utxo>) -> TransactionBuilder {
        let mut builder = TransactionBuilder::new(BtcNetwork::Bitcoin)
            .with_config(config())
            .with_utxos(utxos);
        builder
            .add_output(address(), Amount::from_sat(50_000))
            .set_change_address(address());
        builder
    }

    #[test]
    fn builds_unsigned_transaction_with_change() {
        let built = builder(vec![utxo(100_000)]).build_unsigned().unwrap();

        assert_eq!(built.tx.input.len(), 1);
        assert_eq!(built.tx.output.len(), 2);
        assert_eq!(built.fee.to_sat(), 2_260);
        assert_eq!(built.change.to_sat(), 47_740);
        assert_eq!(built.vsize, 226);
        assert!(built.tx.input[0].script_sig.is_empty());
        assert!(built.tx.input[0].witness.is_empty());
        assert_eq!(built.tx.version, 2);
        assert_eq!(built.tx.lock_time, absolute::LockTime::ZERO);
    }

    #[test]
    fn estimates_fee_from_signed_input_size() {
        let built = builder(vec![utxo(100_000)]).build_unsigned().unwrap();

        assert!(built.fee.to_sat() >= built.vsize as u64 * 10);
    }

    #[test]
    fn selects_enough_inputs_for_outputs_and_fee() {
        let mut builder = builder(vec![utxo(30_000), utxo(40_000), utxo(10_000)]);
        builder.outputs = vec![OutputTarget::new(
            TEST_ADDRESS.to_string(),
            Amount::from_sat(50_000),
        )];
        builder.config.coin_selection = CoinSelectionStrategy::LargestFirst;

        let built = builder.build_unsigned().unwrap();

        assert_eq!(built.tx.input.len(), 2);
        assert!(built.change.to_sat() > 0);
    }

    #[test]
    fn rejects_insufficient_funds() {
        let mut builder = builder(vec![utxo(10_000)]);
        builder.outputs = vec![OutputTarget::new(
            TEST_ADDRESS.to_string(),
            Amount::from_sat(50_000),
        )];

        let err = builder.build_unsigned().unwrap_err();

        assert!(matches!(err, Error::InsufficientFunds));
    }

    #[test]
    fn requires_change_address_for_large_change() {
        let mut builder = builder(vec![utxo(100_000)]);
        builder.change_address = None;

        let err = builder.build_unsigned().unwrap_err();

        assert!(err.to_string().contains("change address"));
    }

    #[test]
    fn adds_small_change_to_fee() {
        let mut builder = builder(vec![utxo(52_000)]);
        builder.outputs = vec![OutputTarget::new(
            TEST_ADDRESS.to_string(),
            Amount::from_sat(50_000),
        )];

        let built = builder.build_unsigned().unwrap();

        assert_eq!(built.change.to_sat(), 0);
        assert_eq!(built.tx.output.len(), 1);
        assert_eq!(built.fee.to_sat(), 2_000);
    }

    #[test]
    fn supports_rbf_sequence() {
        let mut config = config();
        config.rbf = true;
        config.rbf_sequence = 0xFFFFFFFD;
        let mut builder = builder(vec![utxo(100_000)]).with_config(config);
        builder.set_change_address(address());

        let built = builder.build_unsigned().unwrap();

        assert_eq!(built.tx.input[0].sequence, Sequence(0xFFFFFFFD));
    }

    #[test]
    fn supports_lock_time() {
        let mut builder = builder(vec![utxo(100_000)]);
        builder.set_lock_time(800_000);

        let built = builder.build_unsigned().unwrap();

        assert_eq!(
            built.tx.lock_time,
            absolute::LockTime::from_consensus(800_000)
        );
        assert_eq!(built.tx.input[0].sequence, Sequence(0xFFFF_FFFE));
    }

    #[test]
    fn rejects_address_for_another_network() {
        let mut builder = builder(vec![utxo(100_000)]);
        builder.outputs = vec![OutputTarget::new(
            "tb1qw508d6qejxtdg4y5r3zarvary0c5xw7kxpjzsx".to_string(),
            Amount::from_sat(50_000),
        )];

        let err = builder.build_unsigned().unwrap_err();

        assert!(err.to_string().contains("not valid for bitcoin"));
    }

    #[test]
    fn rejects_non_positive_fee_rate() {
        let mut config = config();
        config.fee_rate = 0.0;
        let mut builder = builder(vec![utxo(100_000)]).with_config(config);
        builder.set_change_address(address());

        let err = builder.build_unsigned().unwrap_err();

        assert!(err.to_string().contains("fee rate"));
    }
}
