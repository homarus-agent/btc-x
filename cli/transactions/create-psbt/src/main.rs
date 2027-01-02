//! Create an unsigned Bitcoin PSBT (BIP174) from a JSON request and optional
//! public descriptor wallet JSON.
//!
//! The request schema matches `create-tx`, with extra PSBT-specific options.
//! A public wallet descriptor file can be supplied to derive the change
//! address and attach BIP32 key-origin metadata to the PSBT. By default the
//! PSBT is written to stdout as standard Base64; `--format hex` or `--json`
//! select other output forms.

use std::fs;
use std::io::{self, IsTerminal, Read};
use std::path::PathBuf;

use btcx_lib::{
    create_psbt, Address, CoinSelectionStrategy, CreatePsbtOptions, CreatePsbtResponse,
    CreateTxRequest, Network, PublicWallet, Script, DEFAULT_SCAN_LIMIT,
};

/// Value-taking request field options, mapped to request field names.
const REQUEST_VALUE_OPTIONS: [(&str, &str); 9] = [
    ("--utxos", "utxos"),
    ("--outputs", "outputs"),
    ("--change-address", "change_address"),
    ("--fee-rate", "fee_rate"),
    ("--coin-selection", "coin_selection"),
    ("--lock-time", "lock_time"),
    ("--transaction-version", "version"),
    ("--dust-limit", "dust_limit"),
    ("--min-change", "min_change"),
];

/// Value-taking PSBT-specific options.
const PSBT_VALUE_OPTIONS: [(&str, &str); 5] = [
    ("--wallet-file", "wallet_file"),
    ("--wallet-index", "wallet_index"),
    ("--change-index", "change_index"),
    ("--scan-limit", "scan_limit"),
    ("--format", "format"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum OutputFormat {
    Base64,
    Hex,
}

impl OutputFormat {
    fn parse(value: &str) -> Result<Self, String> {
        match value.trim().to_ascii_lowercase().as_str() {
            "base64" | "b64" => Ok(Self::Base64),
            "hex" => Ok(Self::Hex),
            other => Err(format!(
                "invalid format '{other}' (choose from base64, hex)"
            )),
        }
    }
}

#[derive(Debug)]
struct Config {
    request: CreateTxRequest,
    wallet_file: Option<PathBuf>,
    wallet_index: usize,
    change_index: Option<u32>,
    scan_limit: u32,
    format: OutputFormat,
    json: bool,
    network: Network,
    network_explicit: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            request: CreateTxRequest::default(),
            wallet_file: None,
            wallet_index: 0,
            change_index: None,
            scan_limit: DEFAULT_SCAN_LIMIT,
            format: OutputFormat::Base64,
            json: false,
            network: Network::Bitcoin,
            network_explicit: false,
        }
    }
}

fn request_option_field(flag: &str) -> Option<&'static str> {
    REQUEST_VALUE_OPTIONS
        .iter()
        .find_map(|(name, field)| (*name == flag).then_some(*field))
}

fn psbt_option_field(flag: &str) -> Option<&'static str> {
    PSBT_VALUE_OPTIONS
        .iter()
        .find_map(|(name, field)| (*name == flag).then_some(*field))
}

fn is_value_option(flag: &str) -> bool {
    request_option_field(flag).is_some() || psbt_option_field(flag).is_some()
}

fn split_inline_option(arg: &str) -> Option<(&str, &str)> {
    let (flag, value) = arg.split_once('=')?;
    is_value_option(flag).then_some((flag, value))
}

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

fn network_name(network: Network) -> &'static str {
    match network {
        Network::Bitcoin => "mainnet",
        Network::Testnet => "testnet",
        Network::Signet => "signet",
        Network::Regtest => "regtest",
        _ => "unknown",
    }
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--network NETWORK] [--request JSON | -] [options]\n\n\
         Create an unsigned Bitcoin PSBT (BIP174). The JSON request is supplied with\n\
         --request or read from stdin when --request is omitted (or when it is '-').\n\
         Request fields follow create-tx and may be overridden with named options.\n\
         By default the Base64 PSBT is written to stdout.\n\n\
         Request JSON fields and equivalent options:\n  \
         utxos             (JSON array, required) --utxos JSON: inputs with txid,\n                           vout, amount, and address or script_pubkey; optional\n                           previous_transaction_hex sets the PSBT non-witness UTXO\n  \
         outputs           (JSON array, required) --outputs JSON: outputs with\n                           address and amount\n  \
         change_address    (STRING, optional) --change-address ADDRESS; '' or null\n                           skips this field\n  \
         change_index      (INTEGER, optional) --change-index INTEGER: derive the\n                           change address from the wallet change descriptor\n  \
         fee_rate          (NUMBER, optional) --fee-rate NUMBER: satoshis per vbyte\n  \
         coin_selection    (STRING, optional) --coin-selection STRATEGY:\n                           smallest_first, largest_first, random or\n                           branch_and_bound\n  \
         rbf               (BOOLEAN, optional) --rbf / --no-rbf\n  \
         lock_time         (INTEGER, optional) --lock-time INTEGER; '' or null skips\n                           this field\n  \
         version           (INTEGER, optional) --transaction-version INTEGER\n  \
         dust_limit        (INTEGER, optional) --dust-limit SATOSHIS\n  \
         min_change        (INTEGER, optional) --min-change SATOSHIS\n  \
         shuffle_inputs    (BOOLEAN, optional) --shuffle-inputs / --no-shuffle-inputs\n  \
         shuffle_outputs   (BOOLEAN, optional) --shuffle-outputs / --no-shuffle-outputs\n  \
         wallet_file       (STRING, optional) --wallet-file FILE: public descriptor\n                           JSON (for example bitcoin-core-descriptor-84-pub.json)\n  \
         wallet_index      (INTEGER, optional) --wallet-index INTEGER: entry to use\n                           from wallet file (default: 0)\n  \
         scan_limit        (INTEGER, optional) --scan-limit INTEGER: highest receive\n                           and change index searched for key origins (default: 999)\n  \
         format            (STRING, optional) --format base64|hex (default: base64)\n\n\
         options:\n  \
         -h, --help             (flag) show this help message and exit\n  \
         -V, --version          (flag) print '{program} <version>' and exit\n  \
         --json, --no-json      (flag pair) print a JSON report instead of the bare\n                                  \
         PSBT encoding\n  \
         --network NETWORK      (STRING, optional) one of mainnet, testnet, signet\n                                \
         or regtest (default: wallet file network, otherwise mainnet). Both\n                                \
         --network NETWORK and --network=NETWORK accepted.\n  \
         --request JSON | -     (STRING, optional) request JSON; '-' means stdin.\n                                \
         Both --request JSON and --request=JSON accepted.\n\n\
         All value-taking options accept both --name VALUE and --name=VALUE.\n\n\
         exit codes:\n\
           0  success (the PSBT is written to stdout)\n\
           1  runtime failure (wallet file, PSBT creation or transaction failure)\n\
           2  usage error (bad arguments, malformed JSON or invalid options)\n"
    )
}

fn usage_error(program: &str, message: &str) -> ! {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    std::process::exit(2);
}

fn runtime_error(message: &str) -> ! {
    eprintln!("Error: {message}");
    std::process::exit(1);
}

fn parse_bool(value: &str) -> Result<bool, String> {
    match value {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("expected 'true' or 'false', got '{other}'")),
    }
}

fn apply_request_override(
    request: &mut CreateTxRequest,
    key: &str,
    value: &str,
) -> Result<(), String> {
    match key {
        "utxos" => {
            request.utxos = serde_json::from_str(value)
                .map_err(|error| format!("invalid utxos JSON: {error}"))?;
        }
        "outputs" => {
            request.outputs = serde_json::from_str(value)
                .map_err(|error| format!("invalid outputs JSON: {error}"))?;
        }
        "change_address" => {
            request.change_address = if value.is_empty() || value == "null" {
                None
            } else {
                Some(value.to_string())
            };
        }
        "fee_rate" => {
            request.fee_rate = value
                .parse()
                .map_err(|_| format!("invalid fee_rate: '{value}'"))?;
        }
        "coin_selection" => {
            request.coin_selection = value
                .parse::<CoinSelectionStrategy>()
                .map_err(|error| format!("invalid coin_selection: {error}"))?;
        }
        "rbf" => request.rbf = parse_bool(value)?,
        "lock_time" => {
            request.lock_time = if value.is_empty() || value == "null" {
                None
            } else {
                Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid lock_time: '{value}'"))?,
                )
            };
        }
        "version" => {
            request.version = value
                .parse()
                .map_err(|_| format!("invalid version: '{value}'"))?;
        }
        "dust_limit" => {
            request.dust_limit = value
                .parse()
                .map_err(|_| format!("invalid dust_limit: '{value}'"))?;
        }
        "min_change" => {
            request.min_change = value
                .parse()
                .map_err(|_| format!("invalid min_change: '{value}'"))?;
        }
        "shuffle_inputs" => request.shuffle_inputs = parse_bool(value)?,
        "shuffle_outputs" => request.shuffle_outputs = parse_bool(value)?,
        other => return Err(format!("unknown parameter: {other}")),
    }
    Ok(())
}

fn apply_psbt_override(config: &mut Config, key: &str, value: &str) -> Result<(), String> {
    match key {
        "wallet_file" => {
            config.wallet_file = if value.is_empty() || value == "null" {
                None
            } else {
                Some(PathBuf::from(value))
            };
        }
        "wallet_index" => {
            config.wallet_index = value
                .parse()
                .map_err(|_| format!("invalid wallet_index: '{value}'"))?;
        }
        "change_index" => {
            config.change_index = if value.is_empty() || value == "null" {
                None
            } else {
                Some(
                    value
                        .parse()
                        .map_err(|_| format!("invalid change_index: '{value}'"))?,
                )
            };
        }
        "scan_limit" => {
            config.scan_limit = value
                .parse()
                .map_err(|_| format!("invalid scan_limit: '{value}'"))?;
        }
        "format" => config.format = OutputFormat::parse(value)?,
        other => return Err(format!("unknown parameter: {other}")),
    }
    Ok(())
}

fn read_stdin(program: &str) -> String {
    if io::stdin().is_terminal() {
        usage_error(
            program,
            "no request JSON given; pass --request or pipe input (see --help)",
        );
    }
    let mut buffer = String::new();
    if let Err(error) = io::stdin().read_to_string(&mut buffer) {
        usage_error(program, &format!("failed to read stdin: {error}"));
    }
    buffer
}

fn extra_string(value: &serde_json::Value, key: &str) -> Result<Option<String>, String> {
    match value.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::String(text)) => {
            if text.is_empty() {
                Ok(None)
            } else {
                Ok(Some(text.clone()))
            }
        }
        Some(_) => Err(format!("request field '{key}' must be a string or null")),
    }
}

fn extra_u32(value: &serde_json::Value, key: &str) -> Result<Option<u32>, String> {
    match value.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|number| u32::try_from(number).ok())
            .map(Some)
            .ok_or_else(|| format!("request field '{key}' must be a non-negative 32-bit integer")),
        Some(serde_json::Value::String(text)) if text.is_empty() || text == "null" => Ok(None),
        Some(_) => Err(format!(
            "request field '{key}' must be a non-negative 32-bit integer or null"
        )),
    }
}

fn extra_usize(value: &serde_json::Value, key: &str) -> Result<Option<usize>, String> {
    match value.get(key) {
        None | Some(serde_json::Value::Null) => Ok(None),
        Some(serde_json::Value::Number(number)) => number
            .as_u64()
            .and_then(|number| usize::try_from(number).ok())
            .map(Some)
            .ok_or_else(|| format!("request field '{key}' must be a non-negative integer")),
        Some(_) => Err(format!(
            "request field '{key}' must be a non-negative integer or null"
        )),
    }
}

fn apply_request_extras(config: &mut Config, value: &serde_json::Value) -> Result<(), String> {
    if let Some(wallet_file) = extra_string(value, "wallet_file")? {
        config.wallet_file = Some(PathBuf::from(wallet_file));
    }
    if let Some(wallet_index) = extra_usize(value, "wallet_index")? {
        config.wallet_index = wallet_index;
    }
    if value.get("change_index").is_some() {
        config.change_index = extra_u32(value, "change_index")?;
    }
    if let Some(scan_limit) = extra_u32(value, "scan_limit")? {
        config.scan_limit = scan_limit;
    }
    if let Some(format) = extra_string(value, "format")? {
        config.format = OutputFormat::parse(&format)?;
    }
    Ok(())
}

fn script_type_name(script: &Script, redeem_script: Option<&Script>) -> &'static str {
    if script.is_p2pkh() {
        "p2pkh"
    } else if script.is_v0_p2wpkh() {
        "p2wpkh"
    } else if script.is_p2sh() && redeem_script.is_some_and(|redeem| redeem.is_v0_p2wpkh()) {
        "p2sh-p2wpkh"
    } else if script.is_v1_p2tr() {
        "p2tr"
    } else {
        "unknown"
    }
}

fn psbt_report(response: &CreatePsbtResponse, network: Network) -> serde_json::Value {
    let psbt = &response.psbt;

    let inputs: Vec<serde_json::Value> = psbt
        .unsigned_tx
        .input
        .iter()
        .enumerate()
        .map(|(index, tx_input)| {
            let psbt_input = &psbt.inputs[index];
            let witness_utxo = psbt_input.witness_utxo.as_ref();
            let script = witness_utxo.map(|output| output.script_pubkey.clone());
            let address = script
                .as_ref()
                .and_then(|script| Address::from_script(script, network).ok())
                .map(|address| address.to_string());
            let derivation = psbt_input
                .bip32_derivation
                .values()
                .next()
                .map(|(_, path)| path.to_string())
                .or_else(|| {
                    psbt_input
                        .tap_key_origins
                        .values()
                        .next()
                        .map(|(_, (_, path))| path.to_string())
                });
            serde_json::json!({
                "index": index,
                "transaction_id": tx_input.previous_output.txid.to_string(),
                "output_index": tx_input.previous_output.vout,
                "value_satoshis": witness_utxo.map(|output| output.value),
                "address": address,
                "script_pubkey": script.as_ref().map(hex::encode),
                "script_type": script
                    .as_ref()
                    .map(|script| script_type_name(script, psbt_input.redeem_script.as_deref())),
                "derivation": derivation,
            })
        })
        .collect();

    let outputs: Vec<serde_json::Value> = psbt
        .unsigned_tx
        .output
        .iter()
        .enumerate()
        .map(|(index, output)| {
            let psbt_output = &psbt.outputs[index];
            let address = Address::from_script(&output.script_pubkey, network)
                .ok()
                .map(|address| address.to_string());
            let derivation = psbt_output
                .bip32_derivation
                .values()
                .next()
                .map(|(_, path)| path.to_string())
                .or_else(|| {
                    psbt_output
                        .tap_key_origins
                        .values()
                        .next()
                        .map(|(_, (_, path))| path.to_string())
                });
            serde_json::json!({
                "index": index,
                "address": address,
                "value_satoshis": output.value,
                "script_pubkey": hex::encode(output.script_pubkey.as_bytes()),
                "script_type": script_type_name(
                    &output.script_pubkey,
                    psbt_output.redeem_script.as_deref(),
                ),
                "derivation": derivation,
            })
        })
        .collect();

    serde_json::json!({
        "description": "Unsigned Bitcoin PSBT (BIP174)",
        "network": network_name(network),
        "psbt_base64": response.psbt_base64,
        "psbt_hex": response.psbt_hex,
        "unsigned_transaction_hex": response.unsigned_transaction_hex,
        "fee_satoshis": response.fee_satoshis,
        "fee_rate": response.fee_rate,
        "virtual_size": response.virtual_size,
        "change_satoshis": response.change_satoshis,
        "input_count": psbt.unsigned_tx.input.len(),
        "output_count": psbt.unsigned_tx.output.len(),
        "inputs": inputs,
        "outputs": outputs,
    })
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let program = program_name(&args, "create-psbt");

    let mut request_option: Option<String> = None;
    let mut network_explicit = false;
    let mut network = Network::Bitcoin;
    let mut json_output = false;
    let mut overrides: Vec<(String, String)> = Vec::new();
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let mut index = 0;

    while index < rest.len() {
        let arg = rest[index].as_str();
        if arg == "-h" || arg == "--help" {
            println!("{}", usage(&program));
            return;
        }
        if arg == "-V" || arg == "--version" {
            println!("{program} {}", env!("CARGO_PKG_VERSION"));
            return;
        }
        if arg == "--request" {
            index += 1;
            let value = rest.get(index).unwrap_or_else(|| {
                usage_error(&program, "argument --request: expected one argument")
            });
            request_option = Some(value.clone());
            index += 1;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--request=") {
            request_option = Some(value.to_string());
            index += 1;
            continue;
        }
        if arg == "--network" {
            index += 1;
            let value = rest.get(index).unwrap_or_else(|| {
                usage_error(&program, "argument --network: expected one argument")
            });
            network = parse_network(value).unwrap_or_else(|error| usage_error(&program, &error));
            network_explicit = true;
            index += 1;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--network=") {
            network = parse_network(value).unwrap_or_else(|error| usage_error(&program, &error));
            network_explicit = true;
            index += 1;
            continue;
        }

        match arg {
            "--json" => json_output = true,
            "--no-json" => json_output = false,
            "--rbf" => overrides.push(("rbf".to_string(), "true".to_string())),
            "--no-rbf" => overrides.push(("rbf".to_string(), "false".to_string())),
            "--shuffle-inputs" => {
                overrides.push(("shuffle_inputs".to_string(), "true".to_string()));
            }
            "--no-shuffle-inputs" => {
                overrides.push(("shuffle_inputs".to_string(), "false".to_string()));
            }
            "--shuffle-outputs" => {
                overrides.push(("shuffle_outputs".to_string(), "true".to_string()));
            }
            "--no-shuffle-outputs" => {
                overrides.push(("shuffle_outputs".to_string(), "false".to_string()));
            }
            flag if is_value_option(flag) => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, &format!("argument {flag}: expected one argument"))
                });
                overrides.push((
                    psbt_option_field(flag)
                        .or_else(|| request_option_field(flag))
                        .expect("checked above")
                        .to_string(),
                    value.clone(),
                ));
            }
            _ => {
                if let Some((flag, value)) = split_inline_option(arg) {
                    overrides.push((
                        psbt_option_field(flag)
                            .or_else(|| request_option_field(flag))
                            .expect("checked by split")
                            .to_string(),
                        value.to_string(),
                    ));
                } else if arg.starts_with('-') && arg != "-" {
                    usage_error(&program, &format!("unrecognized arguments: {arg}"));
                } else {
                    usage_error(
                        &program,
                        &format!(
                            "unexpected positional argument '{arg}'; use --request or named options"
                        ),
                    );
                }
            }
        }
        index += 1;
    }

    let raw = match request_option.as_deref() {
        None | Some("-") => read_stdin(&program),
        Some(input) => input.to_string(),
    };

    let value: serde_json::Value = match serde_json::from_str(&raw) {
        Ok(value) => value,
        Err(error) => usage_error(&program, &format!("invalid request JSON: {error}")),
    };

    let mut config = Config::default();
    if let Err(error) = apply_request_extras(&mut config, &value) {
        usage_error(&program, &error);
    }
    config.request = match serde_json::from_value(value) {
        Ok(request) => request,
        Err(error) => usage_error(&program, &format!("invalid request JSON: {error}")),
    };
    config.network = network;
    config.network_explicit = network_explicit;
    config.json = json_output;

    for (key, value) in &overrides {
        let is_psbt_field = PSBT_VALUE_OPTIONS
            .iter()
            .any(|(_, field)| *field == key.as_str());
        let result = if is_psbt_field {
            apply_psbt_override(&mut config, key, value)
        } else {
            apply_request_override(&mut config.request, key, value)
        };
        if let Err(error) = result {
            usage_error(&program, &error);
        }
    }

    if config.change_index.is_some() {
        if config.wallet_file.is_none() {
            usage_error(&program, "change_index requires --wallet-file");
        }
        if config
            .request
            .change_address
            .as_deref()
            .is_some_and(|address| !address.trim().is_empty())
        {
            usage_error(
                &program,
                "change_index cannot be combined with an explicit change_address",
            );
        }
    }

    let wallet = config.wallet_file.as_ref().map(|path| {
        let raw = fs::read_to_string(path).unwrap_or_else(|error| {
            runtime_error(&format!(
                "failed to read wallet file '{}': {error}",
                path.display()
            ))
        });
        PublicWallet::from_json_str(&raw)
            .unwrap_or_else(|error| runtime_error(&format!("invalid wallet file: {error}")))
    });

    if let Some(wallet) = &wallet {
        if let Some(wallet_network) = wallet.network {
            if config.network_explicit {
                if wallet_network != config.network {
                    runtime_error(&format!(
                        "wallet file network '{}' does not match --network '{}'",
                        network_name(wallet_network),
                        network_name(config.network)
                    ));
                }
            } else {
                config.network = wallet_network;
            }
        }
    }

    let options = CreatePsbtOptions {
        wallet: wallet.as_ref(),
        wallet_index: config.wallet_index,
        change_index: config.change_index,
        scan_limit: config.scan_limit,
    };
    let response = create_psbt(&config.request, config.network, &options)
        .unwrap_or_else(|error| runtime_error(&error.to_string()));

    if config.json {
        let report = psbt_report(&response, config.network);
        let serialized = serde_json::to_string_pretty(&report)
            .unwrap_or_else(|error| runtime_error(&format!("failed to serialize report: {error}")));
        println!("{serialized}");
    } else {
        match config.format {
            OutputFormat::Base64 => println!("{}", response.psbt_base64),
            OutputFormat::Hex => println!("{}", response.psbt_hex),
        }
    }
}
