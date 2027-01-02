//! Create an unsigned Bitcoin transaction from a JSON request.
//!
//! The request is supplied with `--request` (or read from stdin when it is
//! omitted or `-`). Optional fields may also be set with named options, so
//! callers do not have to build a complete JSON document. The hex-encoded
//! unsigned transaction is written to stdout.

use std::io::{self, IsTerminal, Read};

use btcx_lib::{create_unsigned, CoinSelectionStrategy, CreateTxRequest, Network};

/// Value-taking option names, mapped to their request field names.
const VALUE_OPTIONS: [(&str, &str); 9] = [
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

/// Returns the request field for a value-taking option name.
fn option_field(flag: &str) -> Option<&'static str> {
    VALUE_OPTIONS
        .iter()
        .find_map(|(name, field)| (*name == flag).then_some(*field))
}

/// Splits a `--name=value` option into its flag and value.
fn split_inline_option(arg: &str) -> Option<(&str, &str)> {
    let (flag, value) = arg.split_once('=')?;
    option_field(flag).map(|_| (flag, value))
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
        "usage: {program} [-h] [-V] [--network NETWORK] [--request JSON | -] [options]\n\n\
         Create an unsigned Bitcoin transaction. The JSON request is supplied with\n\
         --request or read from stdin when --request is omitted (or when it is '-').\n\
         Request fields may be set or overridden with named options.\n\n\
         Request JSON fields and equivalent options:\n  \
         utxos             (JSON array, required) --utxos JSON: inputs with txid,\n                           vout, amount, and address or script_pubkey\n  \
         outputs           (JSON array, required) --outputs JSON: outputs with\n                           address and amount\n  \
         change_address    (STRING, optional) --change-address ADDRESS; '' or null\n                           skips this field\n  \
         fee_rate          (NUMBER, optional) --fee-rate NUMBER: satoshis per vbyte\n  \
         coin_selection    (STRING, optional) --coin-selection STRATEGY:\n                           smallest_first, largest_first, random or\n                           branch_and_bound\n  \
         rbf               (BOOLEAN, optional) --rbf / --no-rbf\n  \
         lock_time         (INTEGER, optional) --lock-time INTEGER; '' or null skips\n                           this field\n  \
         version           (INTEGER, optional) --transaction-version INTEGER\n  \
         dust_limit        (INTEGER, optional) --dust-limit SATOSHIS\n  \
         min_change        (INTEGER, optional) --min-change SATOSHIS\n  \
         shuffle_inputs    (BOOLEAN, optional) --shuffle-inputs / --no-shuffle-inputs\n  \
         shuffle_outputs   (BOOLEAN, optional) --shuffle-outputs / --no-shuffle-outputs\n\n\
         options:\n  \
         -h, --help             (flag) show this help message and exit\n  \
         -V, --version          (flag) print '{program} <version>' and exit\n  \
         --network NETWORK      (STRING, optional) one of mainnet, testnet, signet\n                                \
         or regtest (default: mainnet). Both --network NETWORK and\n                                \
         --network=NETWORK accepted.\n  \
         --request JSON | -     (STRING, optional) request JSON; '-' means stdin.\n                                \
         Both --request JSON and --request=JSON accepted.\n\n\
         All value-taking options accept both --name VALUE and --name=VALUE.\n\n\
         exit codes:\n\
           0  success (the unsigned transaction hex is on stdout)\n\
           1  runtime failure (transaction creation failed)\n\
           2  usage error (bad arguments, malformed JSON or an invalid option)\n"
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

/// Applies one named option override to the parsed request.
fn apply_override(request: &mut CreateTxRequest, key: &str, value: &str) -> Result<(), String> {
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

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let program = program_name(&args, "create-tx");

    let mut request_option: Option<String> = None;
    let mut network = Network::Bitcoin;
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
            index += 1;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--network=") {
            network = parse_network(value).unwrap_or_else(|error| usage_error(&program, &error));
            index += 1;
            continue;
        }

        match arg {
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
            flag if option_field(flag).is_some() => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, &format!("argument {flag}: expected one argument"))
                });
                overrides.push((
                    option_field(flag).expect("checked above").to_string(),
                    value.clone(),
                ));
            }
            _ => {
                if let Some((flag, value)) = split_inline_option(arg) {
                    overrides.push((
                        option_field(flag).expect("checked by split").to_string(),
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

    let mut request: CreateTxRequest = match serde_json::from_str(&raw) {
        Ok(request) => request,
        Err(error) => usage_error(&program, &format!("invalid request JSON: {error}")),
    };
    for (key, value) in &overrides {
        if let Err(error) = apply_override(&mut request, key, value) {
            usage_error(&program, &error);
        }
    }

    match create_unsigned(&request, network) {
        Ok(tx) => println!("{}", tx.to_hex()),
        Err(error) => runtime_error(&format!("failed to create transaction: {error}")),
    }
}
