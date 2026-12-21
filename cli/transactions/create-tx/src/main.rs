//! Create an unsigned Bitcoin transaction from a JSON request.
//!
//! The request is read from the first positional argument (or stdin when it is
//! omitted or `-`). Optional fields may also be set with `key=value` parameters,
//! so callers do not have to build a complete JSON document. The hex-encoded
//! unsigned transaction is written to stdout.

use std::io::{self, IsTerminal, Read};

use btcx_lib::{create_unsigned, CoinSelectionStrategy, CreateTxRequest, Network};

/// Parameters accepted as `key=value` overrides on top of the JSON request.
const OVERRIDE_KEYS: [&str; 12] = [
    "utxos",
    "outputs",
    "change_address",
    "fee_rate",
    "coin_selection",
    "rbf",
    "lock_time",
    "version",
    "dust_limit",
    "min_change",
    "shuffle_inputs",
    "shuffle_outputs",
];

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

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--] [JSON | -] [key=value ...]\n\n\
         Create an unsigned Bitcoin transaction. The JSON request may be given as\n\
         a positional argument, read from stdin when omitted (or when '-' is used),\n\
         and its fields may be overridden with key=value parameters.\n\n\
         positional arguments:\n  \
         JSON            (STRING, optional) the request JSON; '-' means stdin\n  \
         key=value       (STRING, optional) override a request field; repeatable\n\n\
         JSON fields / override keys:\n  \
         utxos             (JSON array, required) inputs: txid, vout, amount, and\n                           address or script_pubkey\n  \
         outputs           (JSON array, required) outputs: address and amount\n  \
         change_address    (STRING, optional) '' or null skips this field\n  \
         fee_rate          (NUMBER, optional) satoshis per vbyte\n  \
         coin_selection    (STRING, optional) smallest_first, largest_first,\n                           random or branch_and_bound\n  \
         rbf               (BOOLEAN, optional) true or false\n  \
         lock_time         (INTEGER, optional) '' or null skips this field\n  \
         version           (INTEGER, optional)\n  \
         dust_limit        (INTEGER, optional) satoshis\n  \
         min_change        (INTEGER, optional) satoshis\n  \
         shuffle_inputs    (BOOLEAN, optional) true or false\n  \
         shuffle_outputs   (BOOLEAN, optional) true or false\n\n\
         options:\n  \
         -h, --help        (flag) show this help message and exit\n  \
         -V, --version     (flag) print '{program} <version>' and exit\n  \
         --                end of options\n\n\
         exit codes:\n\
           0  success (the unsigned transaction hex is on stdout)\n\
           1  runtime failure (transaction creation failed)\n\
           2  usage error (bad arguments, malformed JSON or an invalid override)\n"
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

/// Applies one `key=value` override to the parsed request.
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
            "no JSON given; pass an argument or pipe input (see --help)",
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

    let mut after_terminator = false;
    let mut json_input: Option<String> = None;
    let mut overrides: Vec<(String, String)> = Vec::new();

    for arg in args.iter().skip(1) {
        if !after_terminator {
            match arg.as_str() {
                "-h" | "--help" => {
                    println!("{}", usage(&program));
                    return;
                }
                "-V" | "--version" => {
                    println!("{program} {}", env!("CARGO_PKG_VERSION"));
                    return;
                }
                "--" => {
                    after_terminator = true;
                    continue;
                }
                other if other.starts_with('-') && other != "-" => {
                    usage_error(&program, &format!("unrecognized arguments: {other}"));
                }
                _ => {}
            }
        }

        // A `key=value` token is an override only when the key is one we know;
        // otherwise it stays a positional JSON argument (which may contain '=').
        if let Some((key, value)) = arg.split_once('=') {
            if OVERRIDE_KEYS.contains(&key) {
                overrides.push((key.to_string(), value.to_string()));
                continue;
            }
        }
        if json_input.is_some() {
            usage_error(&program, "only one positional JSON argument is accepted");
        }
        json_input = Some(arg.clone());
    }

    let raw = match json_input {
        Some(ref input) if input == "-" => read_stdin(&program),
        Some(input) => input,
        None => read_stdin(&program),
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

    match create_unsigned(&request, Network::Bitcoin) {
        Ok(tx) => println!("{}", tx.to_hex()),
        Err(error) => runtime_error(&format!("failed to create transaction: {error}")),
    }
}
