//! Sign Bitcoin transactions for the four single-key address types produced by
//! the `derive/` tools.
//!
//! Supported spends:
//!
//! * `p2pkh`        legacy `1...` (pre-segwit sighash)
//! * `p2wpkh`       native segwit `bc1q...` (BIP143)
//! * `p2sh-p2wpkh`  segwit wrapped in P2SH `3...` (BIP143)
//! * `p2tr`         taproot `bc1p...` key-path spend (BIP341, BIP86 tweak)
//!
//! The tool verifies, for every input, that the supplied WIF really controls the
//! supplied address before it signs. It also verifies each signature it
//! produces. A transaction is never returned with an input that was not signed.
//!
//! Input JSON (stdin or `--request`):
//!
//! ```json
//! {
//!   "unsigned_tx_hex": "0100...",
//!   "inputs": [
//!     {
//!       "private_key_wif": "K...",
//!       "address": "bc1q...",
//!       "amount": 12345
//!     }
//!   ]
//! }
//! ```
//!
//! `amount` is the value in satoshis of the output being spent. It is required
//! for segwit and taproot inputs (their sighash commits to it) and ignored for
//! P2PKH.
//!
//! With `--json` the tool prints a report (transaction ID, virtual size, fee, per-input type)
//! instead of the bare signed transaction hex.

use std::io::{IsTerminal, Read};
use std::process::ExitCode;
use std::str::FromStr;

use bitcoin::consensus::encode::{deserialize, serialize};
use bitcoin::secp256k1::{schnorr, KeyPair, Message, Secp256k1};
use bitcoin::util::sighash::{Prevouts, SchnorrSighashType, SighashCache};
use bitcoin::util::taproot::TapTweakHash;
use bitcoin::{
    Address, AddressType, EcdsaSighashType, Network, PrivateKey, PublicKey, Script, Transaction,
    TxOut, Witness,
};
use serde::{Deserialize, Serialize};

/// Human readable description attached to every signing report.
const SIGN_DESCRIPTION: &str =
    "Bitcoin transaction signing (Legacy P2PKH, Native SegWit P2WPKH, Nested SegWit P2SH-P2WPKH, Taproot P2TR)";

/// One signing input: the key, the address it must control, and the value of
/// the output being spent (segwit/taproot only).
#[derive(Debug, Deserialize)]
struct SignInput {
    private_key_wif: String,
    address: String,
    #[serde(default)]
    amount: Option<u64>,
}

/// The request accepted on stdin (or with `--request`).
#[derive(Debug, Deserialize)]
struct SignTxRequest {
    unsigned_tx_hex: String,
    inputs: Vec<SignInput>,
}

/// What kind of script an input spends.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SpendKind {
    P2pkh,
    P2wpkh,
    P2shP2wpkh,
    P2tr,
}

impl SpendKind {
    fn name(self) -> &'static str {
        match self {
            Self::P2pkh => "p2pkh",
            Self::P2wpkh => "p2wpkh",
            Self::P2shP2wpkh => "p2sh-p2wpkh",
            Self::P2tr => "p2tr",
        }
    }
}

/// Per-input signing report.
#[derive(Debug, Serialize)]
struct SignedInputReport {
    index: usize,
    address: String,
    transaction_id: String,
    output_index: u32,
    value_satoshis: Option<u64>,
    script_type: String,
}

/// Per-output report, with the address decoded back from the script when the
/// script is a standard address type.
#[derive(Debug, Serialize)]
struct SignedOutputReport {
    index: usize,
    address: Option<String>,
    value_satoshis: u64,
}

/// The `--json` report.
#[derive(Debug, Serialize)]
struct SignReport {
    description: &'static str,
    network: String,
    transaction_id: String,
    version: i32,
    virtual_size: usize,
    weight: usize,
    input_count: usize,
    output_count: usize,
    input_total_satoshis: Option<u64>,
    output_total_satoshis: u64,
    fee_satoshis: Option<u64>,
    inputs: Vec<SignedInputReport>,
    outputs: Vec<SignedOutputReport>,
    signed_transaction_hex: String,
}

/// The `--check-address` report.
#[derive(Debug, Serialize)]
struct AddressReport {
    network: String,
    address: String,
    script_type: String,
    script_pubkey: String,
    dust_satoshis: u64,
    supported_for_sweep: bool,
}

/// Signs `request` and returns the signed transaction plus a public report.
fn sign_transaction(
    request: &SignTxRequest,
    network: Network,
) -> Result<(Transaction, SignReport), String> {
    let tx_bytes =
        hex::decode(&request.unsigned_tx_hex).map_err(|e| format!("invalid hex: {e}"))?;
    let mut tx: Transaction = deserialize(&tx_bytes)
        .map_err(|e| format!("failed to deserialize unsigned transaction: {e}"))?;

    if request.inputs.len() != tx.input.len() {
        return Err(format!(
            "input count mismatch: transaction has {} inputs, but {} signing inputs were provided",
            tx.input.len(),
            request.inputs.len()
        ));
    }

    let secp = Secp256k1::new();

    // First pass: parse keys, verify each key controls its address, compute the
    // sighash and sign. Nothing is mutated yet, so the sighash cache can borrow
    // the transaction immutably.
    let mut plans = Vec::with_capacity(request.inputs.len());
    for (index, input) in request.inputs.iter().enumerate() {
        let plan = plan_input(&secp, &tx, index, input, network, &request.inputs)?;
        plans.push(plan);
    }

    // Second pass: attach signatures.
    for (index, plan) in plans.iter().enumerate() {
        apply_plan(&mut tx, index, plan);
    }

    let input_total: Option<u64> = if request.inputs.iter().all(|i| i.amount.is_some()) {
        Some(request.inputs.iter().filter_map(|i| i.amount).sum())
    } else {
        None
    };
    let output_total: u64 = tx.output.iter().map(|o| o.value).sum();
    let fee = input_total.map(|total: u64| total.saturating_sub(output_total));

    let report = SignReport {
        description: SIGN_DESCRIPTION,
        network: network_name(network).to_string(),
        transaction_id: tx.txid().to_string(),
        version: tx.version,
        virtual_size: tx.vsize(),
        weight: tx.weight(),
        input_count: tx.input.len(),
        output_count: tx.output.len(),
        input_total_satoshis: input_total,
        output_total_satoshis: output_total,
        fee_satoshis: fee,
        inputs: plans
            .iter()
            .enumerate()
            .map(|(index, plan)| SignedInputReport {
                index,
                address: plan.address.clone(),
                transaction_id: tx.input[index].previous_output.txid.to_string(),
                output_index: tx.input[index].previous_output.vout,
                value_satoshis: plan.amount,
                script_type: plan.kind.name().to_string(),
            })
            .collect(),
        outputs: tx
            .output
            .iter()
            .enumerate()
            .map(|(index, output)| SignedOutputReport {
                index,
                address: Address::from_script(&output.script_pubkey, network)
                    .ok()
                    .map(|a| a.to_string()),
                value_satoshis: output.value,
            })
            .collect(),
        signed_transaction_hex: hex::encode(serialize(&tx)),
    };

    Ok((tx, report))
}

/// A fully computed signature, ready to be attached to an input.
struct SignPlan {
    address: String,
    amount: Option<u64>,
    kind: SpendKind,
    signature: Vec<u8>,
    public_key: Vec<u8>,
    redeem_script: Option<Script>,
}

fn plan_input(
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    tx: &Transaction,
    index: usize,
    input: &SignInput,
    network: Network,
    all_inputs: &[SignInput],
) -> Result<SignPlan, String> {
    let private_key = PrivateKey::from_wif(&input.private_key_wif)
        .map_err(|e| format!("input {index}: invalid WIF: {e}"))?;

    let expected_key_network = if network == Network::Bitcoin {
        Network::Bitcoin
    } else {
        Network::Testnet
    };
    if private_key.network != expected_key_network {
        return Err(format!(
            "input {index}: private key network mismatch ({:?}, expected {:?})",
            private_key.network, expected_key_network
        ));
    }

    let address = parse_address(&input.address, network, &format!("input {index}"))?;

    let public_key = PublicKey::from_private_key(secp, &private_key);
    if !private_key.compressed {
        // Uncompressed keys cannot be used in segwit or taproot, and the
        // derivation tools never emit them. Refuse rather than guess.
        return Err(format!(
            "input {index}: uncompressed WIF is not supported for sweep signing"
        ));
    }

    let address_type = address
        .address_type()
        .ok_or_else(|| format!("input {index}: non-standard address: {}", input.address))?;

    let (kind, expected) = match address_type {
        AddressType::P2pkh => (
            SpendKind::P2pkh,
            Address::p2pkh(&public_key, network),
        ),
        AddressType::P2wpkh => (
            SpendKind::P2wpkh,
            Address::p2wpkh(&public_key, network)
                .map_err(|e| format!("input {index}: cannot build P2WPKH address: {e}"))?,
        ),
        AddressType::P2sh => (
            SpendKind::P2shP2wpkh,
            Address::p2shwpkh(&public_key, network)
                .map_err(|e| format!("input {index}: cannot build P2SH-P2WPKH address: {e}"))?,
        ),
        AddressType::P2tr => {
            let keypair = KeyPair::from_secret_key(secp, &private_key.inner);
            let (internal_key, _) = keypair.x_only_public_key();
            (
                SpendKind::P2tr,
                Address::p2tr(secp, internal_key, None, network),
            )
        }
        _ => {
            return Err(format!(
                "input {index}: address type {address_type} is not a single-key type and is not supported"
            ))
        }
    };

    if expected != address {
        return Err(format!(
            "input {index}: WIF does not control {} (derived {})",
            address, expected
        ));
    }

    let script_pubkey = address.script_pubkey();
    let amount = input.amount;
    let mut sighash_cache = SighashCache::new(tx);

    let (signature, mut plan) = match kind {
        SpendKind::P2pkh => {
            let sighash = sighash_cache
                .legacy_signature_hash(index, &script_pubkey, EcdsaSighashType::All.to_u32())
                .map_err(|e| format!("input {index}: legacy sighash failed: {e}"))?;
            let message = Message::from_slice(sighash.as_ref())
                .map_err(|e| format!("input {index}: invalid sighash: {e}"))?;
            let signature = ecdsa_signature(secp, &message, &private_key, &public_key)
                .map_err(|e| format!("input {index}: {e}"))?;
            (
                signature,
                SignPlan {
                    address: address.to_string(),
                    amount,
                    kind,
                    signature: Vec::new(),
                    public_key: public_key.to_bytes(),
                    redeem_script: None,
                },
            )
        }
        SpendKind::P2wpkh | SpendKind::P2shP2wpkh => {
            let value = amount
                .ok_or_else(|| format!("input {index}: amount is required for segwit inputs"))?;
            // BIP143 scriptCode is the P2PKH script of the key hash.
            let script_code = Script::new_p2pkh(&public_key.pubkey_hash());
            let sighash = sighash_cache
                .segwit_signature_hash(index, &script_code, value, EcdsaSighashType::All)
                .map_err(|e| format!("input {index}: BIP143 sighash failed: {e}"))?;
            let message = Message::from_slice(sighash.as_ref())
                .map_err(|e| format!("input {index}: invalid sighash: {e}"))?;
            let signature = ecdsa_signature(secp, &message, &private_key, &public_key)
                .map_err(|e| format!("input {index}: {e}"))?;
            // P2SH-wrapped spends commit to the v0 witness program as the
            // redeem script: OP_0 <20-byte-key-hash>.
            let redeem_script = if kind == SpendKind::P2shP2wpkh {
                let witness_hash = public_key.wpubkey_hash().ok_or_else(|| {
                    format!("input {index}: cannot build a witness program from this key")
                })?;
                Some(Script::new_v0_p2wpkh(&witness_hash))
            } else {
                None
            };
            (
                signature,
                SignPlan {
                    address: address.to_string(),
                    amount,
                    kind,
                    signature: Vec::new(),
                    public_key: public_key.to_bytes(),
                    redeem_script,
                },
            )
        }
        SpendKind::P2tr => {
            let value = amount
                .ok_or_else(|| format!("input {index}: amount is required for taproot inputs"))?;

            // All prevouts are committed to by a SIGHASH_DEFAULT key-path spend,
            // so every input's amount and script must be known.
            let prevouts = taproot_prevouts(all_inputs, network)?;

            let sighash = sighash_cache
                .taproot_key_spend_signature_hash(
                    index,
                    &Prevouts::All(&prevouts),
                    SchnorrSighashType::Default,
                )
                .map_err(|e| format!("input {index}: BIP341 sighash failed: {e}"))?;
            let message = Message::from_slice(sighash.as_ref())
                .map_err(|e| format!("input {index}: invalid sighash: {e}"))?;

            let keypair = KeyPair::from_secret_key(secp, &private_key.inner);
            let (internal_key, _) = keypair.x_only_public_key();
            let tweak = TapTweakHash::from_key_and_tweak(internal_key, None).to_scalar();
            let tweaked_secret = private_key
                .inner
                .add_tweak(&tweak)
                .map_err(|e| format!("input {index}: taproot key tweak failed: {e}"))?;
            let tweaked_keypair = KeyPair::from_secret_key(secp, &tweaked_secret);
            let (output_key, _) = tweaked_keypair.x_only_public_key();

            let signature: schnorr::Signature =
                secp.sign_schnorr_no_aux_rand(&message, &tweaked_keypair);
            secp.verify_schnorr(&signature, &message, &output_key)
                .map_err(|e| format!("input {index}: self-verification failed: {e}"))?;

            let _ = value;
            (
                signature.as_ref().to_vec(),
                SignPlan {
                    address: address.to_string(),
                    amount,
                    kind,
                    signature: Vec::new(),
                    public_key: Vec::new(),
                    redeem_script: None,
                },
            )
        }
    };

    plan.signature = signature;
    Ok(plan)
}

/// Builds the BIP341 prevout list from every signing input.
fn taproot_prevouts(inputs: &[SignInput], network: Network) -> Result<Vec<TxOut>, String> {
    inputs
        .iter()
        .enumerate()
        .map(|(index, input)| {
            let value = input.amount.ok_or_else(|| {
                format!("input {index}: amount is required when spending taproot")
            })?;
            let address = parse_address(&input.address, network, &format!("input {index}"))?;
            Ok(TxOut {
                value,
                script_pubkey: address.script_pubkey(),
            })
        })
        .collect()
}

/// Parses an address and insists it belongs to `network`.
fn parse_address(value: &str, network: Network, context: &str) -> Result<Address, String> {
    let mut address =
        Address::from_str(value).map_err(|e| format!("{context}: invalid address: {e}"))?;
    if !address_matches_network(&address, network) {
        return Err(format!(
            "{context}: address is for {:?}, expected {:?}",
            address.network, network
        ));
    }
    // Address parsing only encodes the mainnet/testnet family for tb and the
    // shared base58 prefixes, so normalise to the requested network.
    address.network = network;
    Ok(address)
}

/// Checks whether a parsed address can be used on `network`.
fn address_matches_network(address: &Address, network: Network) -> bool {
    match network {
        Network::Bitcoin => address.network == Network::Bitcoin,
        Network::Testnet | Network::Signet => address.network == Network::Testnet,
        Network::Regtest => match address.network {
            Network::Regtest => true,
            Network::Testnet => matches!(
                address.address_type(),
                Some(AddressType::P2pkh | AddressType::P2sh)
            ),
            _ => false,
        },
    }
}

/// Produces a low-S DER ECDSA signature with the SIGHASH_ALL byte appended.
fn ecdsa_signature(
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    message: &Message,
    private_key: &PrivateKey,
    public_key: &PublicKey,
) -> Result<Vec<u8>, String> {
    let mut signature = secp.sign_ecdsa(message, &private_key.inner);
    signature.normalize_s();
    secp.verify_ecdsa(message, &signature, &public_key.inner)
        .map_err(|e| format!("self-verification failed: {e}"))?;
    let mut bytes = signature.serialize_der().to_vec();
    bytes.push(EcdsaSighashType::All.to_u32() as u8);
    Ok(bytes)
}

/// Attaches one planned signature to the transaction.
fn apply_plan(tx: &mut Transaction, index: usize, plan: &SignPlan) {
    match plan.kind {
        SpendKind::P2pkh => {
            tx.input[index].script_sig = bitcoin::blockdata::script::Builder::new()
                .push_slice(&plan.signature)
                .push_slice(&plan.public_key)
                .into_script();
        }
        SpendKind::P2wpkh => {
            tx.input[index].witness =
                Witness::from_vec(vec![plan.signature.clone(), plan.public_key.clone()]);
        }
        SpendKind::P2shP2wpkh => {
            let redeem_script = plan
                .redeem_script
                .as_ref()
                .expect("P2SH-P2WPKH always carries a redeem script");
            tx.input[index].script_sig = bitcoin::blockdata::script::Builder::new()
                .push_slice(redeem_script.as_bytes())
                .into_script();
            tx.input[index].witness =
                Witness::from_vec(vec![plan.signature.clone(), plan.public_key.clone()]);
        }
        SpendKind::P2tr => {
            tx.input[index].witness = Witness::from_vec(vec![plan.signature.clone()]);
        }
    }
}

/// Describes an address without signing anything.
fn check_address(address: &str, network: Network) -> Result<AddressReport, String> {
    let address = parse_address(address, network, "destination")?;
    let address_type = address
        .address_type()
        .ok_or_else(|| "non-standard address".to_string())?;

    let (name, dust, supported) = match address_type {
        AddressType::P2pkh => ("Legacy P2PKH", 546, true),
        AddressType::P2sh => ("Script Hash P2SH", 540, true),
        AddressType::P2wpkh => ("Native SegWit P2WPKH", 294, true),
        AddressType::P2tr => ("Taproot P2TR", 330, true),
        AddressType::P2wsh => ("Native SegWit P2WSH", 330, false),
        _ => ("unsupported", 546, false),
    };

    Ok(AddressReport {
        network: network_name(network).to_string(),
        address: address.to_string(),
        script_type: name.to_string(),
        script_pubkey: hex::encode(address.script_pubkey().as_bytes()),
        dust_satoshis: dust,
        supported_for_sweep: supported,
    })
}

fn network_name(network: Network) -> &'static str {
    match network {
        Network::Bitcoin => "mainnet",
        Network::Testnet => "testnet",
        Network::Signet => "signet",
        Network::Regtest => "regtest",
    }
}

/// Returns the invoked program's file name, without any directory component.
fn program_name(args: &[String], fallback: &str) -> String {
    args.first()
        .map(|arg| {
            std::path::Path::new(arg)
                .file_name()
                .map_or_else(|| arg.clone(), |name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| fallback.to_string())
}

fn parse_network(value: &str) -> Result<Network, String> {
    match value.trim().to_ascii_lowercase().as_str() {
        "mainnet" | "main" | "bitcoin" | "btc" => Ok(Network::Bitcoin),
        "testnet" | "testnet3" | "testnet4" | "test" => Ok(Network::Testnet),
        "signet" => Ok(Network::Signet),
        "regtest" | "reg" => Ok(Network::Regtest),
        _ => Err(format!(
            "argument --network: invalid choice: '{value}' (choose from mainnet, testnet, signet, regtest)"
        )),
    }
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--network NETWORK] [--json | --no-json]\n\
               [--request JSON | -]\n\
               {program} --check-address ADDRESS [--network NETWORK] [--json]\n\n\
         Sign P2PKH, P2WPKH, P2SH-P2WPKH and P2TR inputs. The signed transaction\n\
         hex (or a JSON report with --json) is written to stdout; diagnostics\n\
         go to stderr.\n\n\
         request JSON fields:\n  \
         unsigned_tx_hex  (STRING, required) hex-encoded unsigned transaction\n  \
         inputs           (ARRAY, required) one entry per transaction input:\n  \
           private_key_wif  (STRING, required) WIF private key\n  \
           address          (STRING, required) address the key must control\n  \
           amount           (INTEGER, optional) satoshis spent; required for\n                            segwit and taproot inputs\n\n\
         options:\n  \
         -h, --help              (flag) show this help message and exit\n  \
         -V, --version           (flag) print '{program} <version>' and exit\n  \
         --network NETWORK       (STRING, optional) one of mainnet, testnet, signet\n                                 \
         or regtest (default: mainnet). Both --network NETWORK and\n                                 \
         --network=NETWORK accepted.\n  \
         --json, --no-json       (flag pair) select or suppress the JSON report\n  \
         --request JSON | -      (STRING, optional) request JSON; '-' or omission\n                                 \
         means stdin. Both --request JSON and --request=JSON accepted.\n  \
         --check-address ADDRESS (STRING) describe an address without signing. Both\n                                 \
         --check-address ADDR and --check-address=ADDR accepted.\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (signing error or invalid request data)\n\
           2  usage error (bad arguments, options or request JSON)\n"
    )
}

/// Reports a usage problem with exit code 2.
fn usage_error(program: &str, message: &str) -> ExitCode {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    ExitCode::from(2)
}

fn main() -> ExitCode {
    let all_args: Vec<String> = std::env::args().collect();
    let program = program_name(&all_args, "sign-tx");

    let mut json = false;
    let mut network = Network::Bitcoin;
    let mut check: Option<String> = None;
    let mut request_arg: Option<String> = None;

    let rest: Vec<String> = all_args.into_iter().skip(1).collect();
    let mut index = 0;
    while index < rest.len() {
        let arg = rest[index].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage(&program));
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => {
                println!("{} {}", program, env!("CARGO_PKG_VERSION"));
                return ExitCode::SUCCESS;
            }
            "--json" => json = true,
            "--no-json" => json = false,
            "--network" => {
                index += 1;
                let value = match rest.get(index) {
                    Some(value) => value.clone(),
                    None => return usage_error(&program, "--network requires a network name"),
                };
                network = match parse_network(&value) {
                    Ok(network) => network,
                    Err(error) => return usage_error(&program, &error),
                };
            }
            other if other.starts_with("--network=") => {
                let value = other.strip_prefix("--network=").expect("checked prefix");
                network = match parse_network(value) {
                    Ok(network) => network,
                    Err(error) => return usage_error(&program, &error),
                };
            }
            "--request" => {
                index += 1;
                let value = match rest.get(index) {
                    Some(value) => value.clone(),
                    None => return usage_error(&program, "--request requires a JSON value"),
                };
                request_arg = Some(value);
            }
            other if other.starts_with("--request=") => {
                request_arg = Some(
                    other
                        .strip_prefix("--request=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            "--check-address" => {
                index += 1;
                let value = match rest.get(index) {
                    Some(value) => value.clone(),
                    None => return usage_error(&program, "--check-address requires an address"),
                };
                check = Some(value);
            }
            other if other.starts_with("--check-address=") => {
                check = Some(
                    other
                        .strip_prefix("--check-address=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            other if other.starts_with('-') && other != "-" => {
                return usage_error(&program, &format!("unrecognized arguments: {other}"));
            }
            other => {
                return usage_error(
                    &program,
                    &format!(
                        "unexpected positional argument '{other}'; use --request or --check-address"
                    ),
                );
            }
        }
        index += 1;
    }

    if let Some(address) = check {
        return match check_address(&address, network) {
            Ok(report) => {
                print_report(&report, json, || {
                    format!(
                        "{} {} ({})\nscript_pubkey: {}\ndust: {} satoshis\nsweepable: {}",
                        report.script_type,
                        report.address,
                        report.network,
                        report.script_pubkey,
                        report.dust_satoshis,
                        yes_no(report.supported_for_sweep)
                    )
                });
                ExitCode::SUCCESS
            }
            Err(error) => usage_error(&program, &error),
        };
    }

    let raw = match request_arg {
        Some(ref raw) if raw == "-" => match read_stdin(&program) {
            Ok(value) => value,
            Err(code) => return code,
        },
        Some(raw) => raw,
        None => match read_stdin(&program) {
            Ok(value) => value,
            Err(code) => return code,
        },
    };

    let request: SignTxRequest = match serde_json::from_str(&raw) {
        Ok(request) => request,
        Err(error) => return usage_error(&program, &format!("invalid request JSON: {error}")),
    };

    match sign_transaction(&request, network) {
        Ok((_tx, report)) => {
            print_report(&report, json, || report.signed_transaction_hex.clone());
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("error: {error}");
            ExitCode::from(1)
        }
    }
}

/// Reads the request from stdin, refusing to block on an interactive terminal.
fn read_stdin(program: &str) -> std::result::Result<String, ExitCode> {
    if std::io::stdin().is_terminal() {
        return Err(usage_error(
            program,
            "no request JSON given; pass --request or pipe input (see --help)",
        ));
    }
    let mut buffer = String::new();
    if let Err(error) = std::io::stdin().read_to_string(&mut buffer) {
        eprintln!("error: failed to read stdin: {error}");
        return Err(ExitCode::from(1));
    }
    Ok(buffer)
}

fn print_report<T: Serialize>(report: &T, json: bool, text: impl FnOnce() -> String) {
    if json {
        match to_string_pretty(report) {
            Ok(serialized) => println!("{serialized}"),
            Err(error) => eprintln!("error: failed to serialize report: {error}"),
        }
    } else {
        println!("{}", text());
    }
}

/// Serialises `value` as JSON with four-space indentation, matching gen-electrum-wallets.
fn to_string_pretty<T: Serialize>(value: &T) -> Result<String, String> {
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut buffer = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    value
        .serialize(&mut serializer)
        .map_err(|error| error.to_string())?;
    String::from_utf8(buffer).map_err(|error| error.to_string())
}

fn yes_no(value: bool) -> &'static str {
    if value {
        "yes"
    } else {
        "no"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// BIP143 native P2WPKH example, second input (the P2WPKH one).
    const BIP143_P2WPKH_TX: &str = "0100000002fff7f7881a8099afa6940d42d1e7f6362bec38171ea3edf433541db4e4ad969f0000000000eeffffffef51e1b804cc89d182d279655c3aa89e815b1b309fe287d9b2b55d57b90ec68a0100000000ffffffff02202cb206000000001976a9148280b37df378db99f66f85c95a783a76ac7a6d5988ac9093510d000000001976a9143bde42dbee7e4dbe6a21b2d50ce2f0167faa815988ac11000000";
    const BIP143_P2WPKH_SIG: &str = "304402203609e17b84f6a7d30c80bfa610b5b4542f32a8a0d5447a12fb1366d7f01cc44a0220573a954c4518331561406f90300e8f3358f51928d43c212a8caed02de67eebee01";
    const BIP143_P2WPKH_PUB: &str =
        "025476c2e83188368da1ff3e292e7acafcdb3566bb0ad253f62fc70f07aeee6357";

    /// BIP143 P2SH-P2WPKH example, single input. The expected signed
    /// transaction is reproduced byte for byte.
    const BIP143_P2SH_UNSIGNED: &str = "0100000001db6b1b20aa0fd7b23880be2ecbd4a98130974cf4748fb66092ac4d3ceb1a54770100000000feffffff02b8b4eb0b000000001976a914a457b684d7f0d539a46a45bbc043f35b59d0d96388ac0008af2f000000001976a914fd270b1ee6abcaea97fea7ad0402e8bd8ad6d77c88ac92040000";
    const BIP143_P2SH_SIGNED: &str = "01000000000101db6b1b20aa0fd7b23880be2ecbd4a98130974cf4748fb66092ac4d3ceb1a5477010000001716001479091972186c449eb1ded22b78e40d009bdf0089feffffff02b8b4eb0b000000001976a914a457b684d7f0d539a46a45bbc043f35b59d0d96388ac0008af2f000000001976a914fd270b1ee6abcaea97fea7ad0402e8bd8ad6d77c88ac02473044022047ac8e878352d3ebbde1c94ce3a10d057c24175747116f8288e5d794d12d482f0220217f36a485cae903c713331d877c1f64677e3622ad4010726870540656fe9dcb012103ad1d8e89212f0b92c74d23bb710c00662ad1470198ac48c43f7d6f93a2a2687392040000";

    fn input(wif: &str, address: &str, amount: Option<u64>) -> SignInput {
        SignInput {
            private_key_wif: wif.to_string(),
            address: address.to_string(),
            amount,
        }
    }

    #[test]
    fn signs_the_bip143_p2sh_p2wpkh_vector() {
        let request = SignTxRequest {
            unsigned_tx_hex: BIP143_P2SH_UNSIGNED.to_string(),
            inputs: vec![input(
                "L57KYn5isHFThD4cohjJgLTZA2vaxnMMKWngnzbttF159yH9dARf",
                "38BW8nqpHSWpkf5sXrQd2xYwvnPJwP59ic",
                Some(1_000_000_000),
            )],
        };

        let (tx, report) = sign_transaction(&request, Network::Bitcoin).expect("signs");

        assert_eq!(hex::encode(serialize(&tx)), BIP143_P2SH_SIGNED);
        assert_eq!(report.inputs[0].script_type, "p2sh-p2wpkh");
    }

    #[test]
    fn signs_the_bip143_native_p2wpkh_vector() {
        let request = SignTxRequest {
            unsigned_tx_hex: BIP143_P2WPKH_TX.to_string(),
            inputs: vec![
                input(
                    "L57KYn5isHFThD4cohjJgLTZA2vaxnMMKWngnzbttF159yH9dARf",
                    "38BW8nqpHSWpkf5sXrQd2xYwvnPJwP59ic",
                    Some(1_000_000_000),
                ),
                input(
                    "KzVTBhbMaKrAYagJ11VdTaBrb6yzLykLGyuMBkf9sCFPDxdT8shL",
                    "bc1qr583w2swedy2acd7rung055k8t3n7udp7vyzyg",
                    Some(600_000_000),
                ),
            ],
        };

        let (_, report) = sign_transaction(&request, Network::Bitcoin).expect("signs");

        assert_eq!(report.inputs[1].script_type, "p2wpkh");
        assert!(report.signed_transaction_hex.contains(BIP143_P2WPKH_SIG));
        assert!(report.signed_transaction_hex.contains(BIP143_P2WPKH_PUB));
    }

    #[test]
    fn signs_a_bip86_key_path_spend() {
        // BIP86 test vector: m/86'/0'/0'/0/0 for the "abandon ... about" seed.
        let request = SignTxRequest {
            unsigned_tx_hex: "010000000100000000000000000000000000000000000000000000000000000000000000010000000000ffffffff01a0860100000000001600141d0f172a0ecb48aee1be1f2687d2963ae33f71a100000000".to_string(),
            inputs: vec![input(
                "KyRv5iFPHG7iB5E4CqvMzH3WFJVhbfYK4VY7XAedd9Ys69mEsPLQ",
                "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
                Some(100_000),
            )],
        };

        let (tx, report) = sign_transaction(&request, Network::Bitcoin).expect("signs");

        assert_eq!(report.inputs[0].script_type, "p2tr");
        assert_eq!(tx.input[0].witness.len(), 1);
        assert_eq!(tx.input[0].witness.to_vec()[0].len(), 64);
        assert!(tx.input[0].script_sig.is_empty());
    }

    #[test]
    fn rejects_a_wif_that_does_not_control_the_address() {
        let request = SignTxRequest {
            unsigned_tx_hex: BIP143_P2SH_UNSIGNED.to_string(),
            inputs: vec![input(
                "KzVTBhbMaKrAYagJ11VdTaBrb6yzLykLGyuMBkf9sCFPDxdT8shL",
                "38BW8nqpHSWpkf5sXrQd2xYwvnPJwP59ic",
                Some(1_000_000_000),
            )],
        };

        let error = sign_transaction(&request, Network::Bitcoin).expect_err("must reject");

        assert!(error.contains("WIF does not control"), "{error}");
    }

    #[test]
    fn rejects_segwit_inputs_without_an_amount() {
        let request = SignTxRequest {
            unsigned_tx_hex: BIP143_P2SH_UNSIGNED.to_string(),
            inputs: vec![input(
                "L57KYn5isHFThD4cohjJgLTZA2vaxnMMKWngnzbttF159yH9dARf",
                "38BW8nqpHSWpkf5sXrQd2xYwvnPJwP59ic",
                None,
            )],
        };

        let error = sign_transaction(&request, Network::Bitcoin).expect_err("must reject");

        assert!(error.contains("amount is required"), "{error}");
    }

    #[test]
    fn describes_address_types() {
        let p2tr = check_address(
            "bc1p5cyxnuxmeuwuvkwfem96lqzszd02n6xdcjrs20cac6yqjjwudpxqkedrcr",
            Network::Bitcoin,
        )
        .expect("valid");
        assert_eq!(p2tr.script_type, "Taproot P2TR");
        assert_eq!(p2tr.dust_satoshis, 330);
        assert!(p2tr.supported_for_sweep);

        assert!(check_address(
            "bc1qw508d6qejxtdg4y5r3zarvary0c5xw7kv8f3t4",
            Network::Testnet
        )
        .is_err());
    }
}
