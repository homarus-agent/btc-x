// Sat-sweeper: watches the well-known all-zeros BIP39 seed's m/84'/0'/0' addresses
// for incoming deposits via ZMQ, and races to sweep them before competing bots,
// bumping fees on detected replacement attempts (RBF war).
//
// NOTE ON CRATE VERSIONS: rust-bitcoin's API (especially around bip32, sighash,
// and script building) has changed across versions. This is written against
// bitcoin = "0.30.2" and bitcoincore-rpc = "0.17.0" as pinned in Cargo.toml.
// If `cargo build` reports errors, the most likely drift points are:
//   - Builder::push_slice's exact trait bound
//   - Address::from_str / require_network
//   - SighashCache::segwit_signature_hash's exact name/signature
// Check https://docs.rs/bitcoin/0.30.2 for the exact signatures if so.

use std::collections::HashMap;
use std::str::FromStr;
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use bip39::{Language, Mnemonic};
use bitcoin::absolute::LockTime;
use bitcoin::bip32::{ChildNumber, DerivationPath, ExtendedPrivKey};
use bitcoin::blockdata::opcodes::all::{OP_CHECKSIG, OP_DUP, OP_EQUALVERIFY, OP_HASH160};
use bitcoin::blockdata::script::Builder;
use bitcoin::consensus::encode::deserialize;
use bitcoin::hashes::Hash;
use bitcoin::secp256k1::{Message, Secp256k1};
use bitcoin::sighash::{EcdsaSighashType, SighashCache};
use bitcoin::{
    Address, Network, OutPoint, PrivateKey, PublicKey, ScriptBuf, Sequence, Transaction, TxIn,
    TxOut, Txid, Witness,
};
use bitcoincore_rpc::{Auth, Client, RpcApi};
use serde::Deserialize;

/// Approximate vsize (in vbytes) of a 1-input (P2WPKH) / 1-output (P2WPKH) transaction.
/// Used for fee estimation. Real vsize is ~110-111 vB; we use a slightly conservative value.
const EST_VSIZE: u64 = 111;

/// Dust threshold for a P2WPKH output (sats). Outputs below this are non-standard/rejected.
const DUST_LIMIT_SATS: u64 = 294;

#[derive(Debug, Deserialize, Clone)]
struct Config {
    network: String,
    mnemonic: String,
    passphrase: String,
    derive_count: u32,
    primary_rpc_url: String,
    primary_rpc_user: String,
    primary_rpc_pass: String,
    secondary_rpc_url: String,
    secondary_rpc_user: String,
    secondary_rpc_pass: String,
    zmq_rawtx_endpoint: String,
    destination_address: String,
    initial_feerate_sat_vb: u64,
    fee_bump_sat_vb: u64,
    max_feerate_sat_vb: u64,
    max_replacements: u32,
}

#[derive(Clone)]
struct WatchedOutput {
    privkey: PrivateKey,
    pubkey: PublicKey,
    chain: u32,
    index: u32,
}

struct ClaimState {
    deposit_outpoint: OutPoint,
    input_value: u64,
    our_txid: Txid,
    current_feerate_sat_vb: u64,
    replacements: u32,
    watched: WatchedOutput,
}

fn load_config(path: &str) -> Result<Config> {
    let content = std::fs::read_to_string(path)
        .with_context(|| format!("reading config file {path}"))?;
    let cfg: Config =
        toml::from_str(&content).with_context(|| format!("parsing config file {path}"))?;
    Ok(cfg)
}

/// Derives all watched P2WPKH addresses for chains 0 (receive) and 1 (change)
/// under m/84'/0'/0', keyed by scriptPubKey for O(1) lookup against incoming tx outputs.
fn derive_watch_map(
    cfg: &Config,
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    network: Network,
) -> Result<HashMap<ScriptBuf, WatchedOutput>> {
    let mnemonic = Mnemonic::parse_in(Language::English, &cfg.mnemonic)
        .map_err(|e| anyhow!("invalid mnemonic: {e}"))?;
    let seed = mnemonic.to_seed(&cfg.passphrase);
    let master = ExtendedPrivKey::new_master(network, &seed)
        .map_err(|e| anyhow!("failed to create master key: {e}"))?;

    let mut map = HashMap::new();

    for chain in [0u32, 1u32] {
        let base_path = DerivationPath::from_str(&format!("m/84'/0'/0'/{chain}"))
            .map_err(|e| anyhow!("bad derivation path: {e}"))?;
        let base_xpriv = master
            .derive_priv(secp, &base_path)
            .map_err(|e| anyhow!("derive_priv failed: {e}"))?;

        for index in 0..cfg.derive_count {
            let child_number = ChildNumber::from_normal_idx(index)
                .map_err(|e| anyhow!("bad child index {index}: {e}"))?;
            let child = base_xpriv
                .ckd_priv(secp, child_number)
                .map_err(|e| anyhow!("ckd_priv failed at index {index}: {e}"))?;

            let privkey = PrivateKey::new(child.private_key, network);
            let pubkey = PublicKey::from_private_key(secp, &privkey);
            let address = Address::p2wpkh(&pubkey, network)
                .map_err(|e| anyhow!("p2wpkh address build failed: {e}"))?;
            let script_pubkey = address.script_pubkey();

            map.insert(
                script_pubkey,
                WatchedOutput {
                    privkey,
                    pubkey,
                    chain,
                    index,
                },
            );
        }
    }

    Ok(map)
}

/// Builds and signs a sweep transaction spending `deposit_outpoint` (worth `input_value` sats,
/// controlled by `watched`'s key) entirely to `dest_script`, minus a fee computed from
/// `feerate_sat_vb`. Returns the signed transaction and the fee actually used.
fn build_and_sign_sweep(
    secp: &Secp256k1<bitcoin::secp256k1::All>,
    watched: &WatchedOutput,
    deposit_outpoint: OutPoint,
    input_value: u64,
    dest_script: &ScriptBuf,
    feerate_sat_vb: u64,
) -> Result<(Transaction, u64)> {
    let fee = feerate_sat_vb.saturating_mul(EST_VSIZE);
    if fee >= input_value {
        return Err(anyhow!(
            "fee {fee} sats would consume/exceed input value {input_value} sats, aborting"
        ));
    }
    let output_value = input_value - fee;
    if output_value < DUST_LIMIT_SATS {
        return Err(anyhow!(
            "resulting output {output_value} sats is below dust limit, aborting"
        ));
    }

    let mut tx = Transaction {
        version: 2,
        lock_time: LockTime::ZERO,
        input: vec![TxIn {
            previous_output: deposit_outpoint,
            script_sig: ScriptBuf::new(),
            sequence: Sequence(0xFFFFFFFD), // explicit RBF signaling
            witness: Witness::new(),
        }],
        output: vec![TxOut {
            value: output_value,
            script_pubkey: dest_script.clone(),
        }],
    };

    // BIP143 scriptCode for P2WPKH is the equivalent P2PKH script for the same pubkey hash.
    let wpkh = watched
        .pubkey
        .wpubkey_hash()
        .map_err(|e| anyhow!("pubkey not compressed, cannot derive wpkh: {e}"))?;
    let script_code = Builder::new()
        .push_opcode(OP_DUP)
        .push_opcode(OP_HASH160)
        .push_slice(wpkh.as_byte_array())
        .push_opcode(OP_EQUALVERIFY)
        .push_opcode(OP_CHECKSIG)
        .into_script();

    let sighash = {
        let mut cache = SighashCache::new(&tx);
        cache
            .segwit_signature_hash(0, &script_code, input_value, EcdsaSighashType::All)
            .map_err(|e| anyhow!("sighash computation failed: {e}"))?
    };

    let msg = Message::from_digest_slice(sighash.as_byte_array())
        .map_err(|e| anyhow!("message construction failed: {e}"))?;
    let sig = secp.sign_ecdsa(&msg, &watched.privkey.inner);

    let mut sig_bytes = sig.serialize_der().to_vec();
    sig_bytes.push(EcdsaSighashType::All as u8);

    let pubkey_bytes = watched.pubkey.to_bytes();
    tx.input[0].witness = Witness::from_slice(&[sig_bytes, pubkey_bytes]);

    Ok((tx, fee))
}

/// Broadcasts the same signed transaction to both nodes in sequence (both are fast local calls).
fn broadcast_pair(
    primary: &Client,
    secondary: &Client,
    tx: &Transaction,
) -> (Result<Txid>, Result<Txid>) {
    let r1 = primary
        .send_raw_transaction(tx)
        .map_err(|e| anyhow!("primary broadcast failed: {e}"));
    let r2 = secondary
        .send_raw_transaction(tx)
        .map_err(|e| anyhow!("secondary broadcast failed: {e}"));
    (r1, r2)
}

fn log_broadcast_results(txid: Txid, r1: &Result<Txid>, r2: &Result<Txid>) {
    match r1 {
        Ok(_) => log::info!("[primary]   broadcast OK:   {txid}"),
        Err(e) => log::warn!("[primary]   broadcast FAIL: {e}"),
    }
    match r2 {
        Ok(_) => log::info!("[secondary] broadcast OK:   {txid}"),
        Err(e) => log::warn!("[secondary] broadcast FAIL: {e}"),
    }
}

/// Runs in a dedicated OS thread (zmq's Rust bindings are blocking). Forwards every
/// deserialized transaction seen on the ZMQ rawtx feed to the main thread via `sender`.
fn spawn_zmq_listener(endpoint: String, sender: mpsc::Sender<Transaction>) {
    std::thread::spawn(move || loop {
        let ctx = zmq::Context::new();
        let socket = match ctx.socket(zmq::SUB) {
            Ok(s) => s,
            Err(e) => {
                log::error!("zmq socket creation failed: {e}, retrying in 2s");
                std::thread::sleep(Duration::from_secs(2));
                continue;
            }
        };
        if let Err(e) = socket.connect(&endpoint) {
            log::error!("zmq connect to {endpoint} failed: {e}, retrying in 2s");
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }
        if let Err(e) = socket.set_subscribe(b"rawtx") {
            log::error!("zmq subscribe failed: {e}, retrying in 2s");
            std::thread::sleep(Duration::from_secs(2));
            continue;
        }

        log::info!("ZMQ listener connected to {endpoint}, subscribed to rawtx");

        loop {
            match socket.recv_multipart(0) {
                Ok(frames) if frames.len() >= 2 => {
                    let raw = &frames[1];
                    match deserialize::<Transaction>(raw) {
                        Ok(tx) => {
                            if sender.send(tx).is_err() {
                                log::error!("main thread channel closed, stopping zmq listener");
                                return;
                            }
                        }
                        Err(e) => log::warn!("failed to deserialize tx from zmq: {e}"),
                    }
                }
                Ok(_) => { /* unexpected frame count, ignore */ }
                Err(e) => {
                    log::error!("zmq recv error: {e}, reconnecting in 2s");
                    std::thread::sleep(Duration::from_secs(2));
                    break; // break inner loop to reconnect
                }
            }
        }
    });
}

fn program_name() -> String {
    std::env::args()
        .next()
        .map(|arg| {
            std::path::Path::new(&arg)
                .file_name()
                .map_or_else(|| arg.clone(), |name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "sweeper-rust".to_string())
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-c CONFIG] [--config CONFIG]\n\n\
         Watch derived addresses over ZMQ and sweep deposits with RBF fee bumps.\n\n\
         options:\n  \
         -h, --help        (flag) show this help message and exit\n  \
         -V, --version     (flag) print '{program} <version>' and exit\n  \
         -c, --config CONFIG\n                      \
         (PATH, optional) configuration file (default: config.toml).\n                      \
         Both --config PATH and --config=PATH accepted.\n"
    )
}

fn usage_error(program: &str, message: &str) -> ! {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    std::process::exit(2);
}

fn parse_args(program: &str) -> std::result::Result<String, i32> {
    let mut config = "config.toml".to_string();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage(program));
                return Err(0);
            }
            "-V" | "--version" => {
                println!("{program} {}", env!("CARGO_PKG_VERSION"));
                return Err(0);
            }
            "-c" | "--config" => {
                index += 1;
                config = args
                    .get(index)
                    .cloned()
                    .ok_or_else(|| {
                        usage_error(program, &format!("argument {arg}: expected one argument"))
                    })?;
            }
            other if other.starts_with("--config=") => {
                config = other
                    .strip_prefix("--config=")
                    .expect("checked prefix")
                    .to_string();
            }
            other if other.starts_with('-') => {
                usage_error(program, &format!("unrecognized arguments: {other}"));
            }
            other => {
                usage_error(
                    program,
                    &format!("unexpected positional argument '{other}'; use --config"),
                );
            }
        }
        index += 1;
    }

    Ok(config)
}

fn main() -> Result<()> {
    env_logger::init();

    let program = program_name();
    let config_path = match parse_args(&program) {
        Ok(path) => path,
        Err(code) => std::process::exit(code),
    };
    let cfg = load_config(&config_path)?;

    let network = match cfg.network.as_str() {
        "bitcoin" => Network::Bitcoin,
        "testnet" => Network::Testnet,
        "signet" => Network::Signet,
        "regtest" => Network::Regtest,
        other => return Err(anyhow!("unknown network in config: {other}")),
    };

    let secp = Secp256k1::new();
    let watch_map = derive_watch_map(&cfg, &secp, network)?;
    log::info!(
        "Derived and watching {} addresses (chains 0 and 1, {} each)",
        watch_map.len(),
        cfg.derive_count
    );

    let dest_address = Address::from_str(&cfg.destination_address)
        .map_err(|e| anyhow!("invalid destination_address: {e}"))?
        .require_network(network)
        .map_err(|e| anyhow!("destination_address does not match network: {e}"))?;
    let dest_script = dest_address.script_pubkey();

    let primary = Client::new(
        &cfg.primary_rpc_url,
        Auth::UserPass(cfg.primary_rpc_user.clone(), cfg.primary_rpc_pass.clone()),
    )
    .context("connecting to primary (standalone) node")?;
    let secondary = Client::new(
        &cfg.secondary_rpc_url,
        Auth::UserPass(
            cfg.secondary_rpc_user.clone(),
            cfg.secondary_rpc_pass.clone(),
        ),
    )
    .context("connecting to secondary (BTCPay) node")?;

    let info = primary
        .get_blockchain_info()
        .context("primary node unreachable via RPC")?;
    log::info!(
        "Primary node OK — chain: {}, blocks: {}",
        info.chain,
        info.blocks
    );
    let info2 = secondary
        .get_blockchain_info()
        .context("secondary node unreachable via RPC")?;
    log::info!(
        "Secondary node OK — chain: {}, blocks: {}",
        info2.chain,
        info2.blocks
    );

    let (tx_sender, tx_receiver) = mpsc::channel::<Transaction>();
    spawn_zmq_listener(cfg.zmq_rawtx_endpoint.clone(), tx_sender);

    let mut claims: HashMap<OutPoint, ClaimState> = HashMap::new();

    log::info!("Ready. Waiting for transactions touching watched addresses...");

    for incoming_tx in tx_receiver {
        let incoming_txid = incoming_tx.txid();

        // --- Case 1: this tx pays one of our watched addresses -> new deposit, sweep it. ---
        for (vout, output) in incoming_tx.output.iter().enumerate() {
            if let Some(watched) = watch_map.get(&output.script_pubkey) {
                let deposit_outpoint = OutPoint {
                    txid: incoming_txid,
                    vout: vout as u32,
                };
                if claims.contains_key(&deposit_outpoint) {
                    continue; // already racing for this one
                }

                log::info!(
                    "DEPOSIT DETECTED: {} sats at {}:{} (chain {}, index {})",
                    output.value,
                    incoming_txid,
                    vout,
                    watched.chain,
                    watched.index
                );

                match build_and_sign_sweep(
                    &secp,
                    watched,
                    deposit_outpoint,
                    output.value,
                    &dest_script,
                    cfg.initial_feerate_sat_vb,
                ) {
                    Ok((sweep_tx, fee)) => {
                        let sweep_txid = sweep_tx.txid();
                        let (r1, r2) = broadcast_pair(&primary, &secondary, &sweep_tx);
                        log_broadcast_results(sweep_txid, &r1, &r2);
                        if r1.is_ok() || r2.is_ok() {
                            claims.insert(
                                deposit_outpoint,
                                ClaimState {
                                    deposit_outpoint,
                                    input_value: output.value,
                                    our_txid: sweep_txid,
                                    current_feerate_sat_vb: cfg.initial_feerate_sat_vb,
                                    replacements: 0,
                                    watched: watched.clone(),
                                },
                            );
                        }
                    }
                    Err(e) => log::error!("failed to build initial sweep tx: {e}"),
                }
            }
        }

        // --- Case 2: this tx spends an outpoint we're already claiming, and it isn't ---
        // --- ours -> a competitor's (replacement) transaction. Bump fee and re-fire.  ---
        for input in &incoming_tx.input {
            let deposit_outpoint = input.previous_output;
            // Borrow-check: read what we need, then mutate, to avoid holding a mutable
            // borrow of `claims` across the signing call below.
            let needs_replacement = match claims.get(&deposit_outpoint) {
                Some(claim) => claim.our_txid != incoming_txid,
                None => false,
            };
            if !needs_replacement {
                continue;
            }

            let claim = claims.get(&deposit_outpoint).unwrap();
            if claim.replacements >= cfg.max_replacements {
                log::warn!(
                    "Max replacements ({}) reached for {:?}, no longer competing",
                    cfg.max_replacements,
                    deposit_outpoint
                );
                continue;
            }

            let next_feerate = (claim.current_feerate_sat_vb + cfg.fee_bump_sat_vb)
                .min(cfg.max_feerate_sat_vb);

            log::warn!(
                "CONFLICT on {:?}: competitor tx {} seen, bumping feerate {} -> {} sat/vB",
                deposit_outpoint,
                incoming_txid,
                claim.current_feerate_sat_vb,
                next_feerate
            );

            let watched = claim.watched.clone();
            let input_value = claim.input_value;

            match build_and_sign_sweep(
                &secp,
                &watched,
                deposit_outpoint,
                input_value,
                &dest_script,
                next_feerate,
            ) {
                Ok((sweep_tx, fee)) => {
                    let sweep_txid = sweep_tx.txid();
                    let (r1, r2) = broadcast_pair(&primary, &secondary, &sweep_tx);
                    log_broadcast_results(sweep_txid, &r1, &r2);
                    if r1.is_ok() || r2.is_ok() {
                        if let Some(claim) = claims.get_mut(&deposit_outpoint) {
                            claim.our_txid = sweep_txid;
                            claim.current_feerate_sat_vb = next_feerate;
                            let _ = fee; // fee already encoded in current_feerate_sat_vb tracking
                            claim.replacements += 1;
                        }
                    }
                }
                Err(e) => {
                    log::error!(
                        "failed to build replacement tx for {deposit_outpoint:?}: {e}"
                    );
                }
            }
        }
    }

    Ok(())
}
