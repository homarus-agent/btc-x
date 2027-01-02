use reqwest::blocking::get;
use serde::Deserialize;
use std::env;
use std::process;

#[derive(Deserialize, serde::Serialize)]
struct TxInput {
    #[serde(rename(deserialize = "txid", serialize = "transaction_id"))]
    transaction_id: String,
    #[serde(rename(deserialize = "vout", serialize = "output_index"))]
    output_index: u32,
    #[serde(rename(deserialize = "prevout", serialize = "previous_output"))]
    previous_output: Option<TxOutput>,
    #[serde(rename(deserialize = "scriptsig", serialize = "script_sig"))]
    script_sig: String,
    #[serde(rename(deserialize = "scriptsig_asm", serialize = "script_sig_asm"))]
    script_sig_asm: String,
    witness: Option<Vec<String>>,
    sequence: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct TxOutput {
    #[serde(rename(deserialize = "scriptpubkey", serialize = "script_pubkey"))]
    script_pubkey: String,
    #[serde(rename(deserialize = "scriptpubkey_asm", serialize = "script_pubkey_asm"))]
    script_pubkey_asm: String,
    #[serde(rename(deserialize = "scriptpubkey_type", serialize = "script_pubkey_type"))]
    script_pubkey_type: String,
    #[serde(rename(deserialize = "scriptpubkey_address", serialize = "script_pubkey_address"))]
    script_pubkey_address: Option<String>,
    #[serde(rename(deserialize = "value", serialize = "value_satoshis"))]
    value_satoshis: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct TransactionInfo {
    #[serde(rename(deserialize = "txid", serialize = "transaction_id"))]
    transaction_id: String,
    version: u32,
    #[serde(rename(deserialize = "locktime", serialize = "lock_time"))]
    lock_time: u32,
    #[serde(rename(deserialize = "vin", serialize = "inputs"))]
    inputs: Vec<TxInput>,
    #[serde(rename(deserialize = "vout", serialize = "outputs"))]
    outputs: Vec<TxOutput>,
    #[serde(rename(deserialize = "size", serialize = "size_bytes"))]
    size_bytes: u32,
    weight: u32,
    #[serde(rename(deserialize = "fee", serialize = "fee_satoshis"))]
    fee_satoshis: u64,
    status: TxStatus,
}

#[derive(Deserialize, serde::Serialize)]
struct TxStatus {
    confirmed: bool,
    block_height: Option<u64>,
    block_hash: Option<String>,
    block_time: Option<u64>,
}

/// Human readable description attached to every transaction report.
const DESCRIPTION: &str = "Blockstream Esplora transaction (mainnet)";

/// Adds the `description` marker without changing the rest of the transaction shape.
#[derive(serde::Serialize)]
struct TransactionReport<'a> {
    description: &'static str,
    #[serde(flatten)]
    transaction: &'a TransactionInfo,
}

/// Exit codes: 0 success, 1 runtime failure, 2 usage error.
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

/// Serialises `value` as JSON with four-space indentation, matching gen-electrum-wallets.
fn to_string_pretty<T: serde::Serialize>(value: &T) -> Result<String, String> {
    let formatter = serde_json::ser::PrettyFormatter::with_indent(b"    ");
    let mut buffer = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut buffer, formatter);
    value
        .serialize(&mut serializer)
        .map_err(|error| error.to_string())?;
    String::from_utf8(buffer).map_err(|error| error.to_string())
}

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-v] --txid TXID\n\n\
         Look up a Bitcoin transaction by txid using the Blockstream Esplora API.\n\
         The JSON report is written to stdout; human-readable detail goes to stderr\n\
         only with --verbose.\n\n\
         options:\n  \
         -h, --help    (flag) show this help message and exit\n  \
         -V, --version (flag) print '{program} <version>' and exit\n  \
         -v, --verbose (flag) print a human-readable summary to stderr\n  \
         --txid TXID   (STRING, required) 64 hexadecimal characters. Both\n                \
         --txid TXID and --txid=TXID accepted.\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (network, HTTP or API error)\n\
           2  usage error (bad arguments or an invalid txid)\n"
    )
}

fn usage_error(program: &str, message: &str) -> ! {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    process::exit(2);
}

fn runtime_error(message: &str) -> ! {
    eprintln!("Error: {message}");
    process::exit(1);
}

fn valid_txid(txid: &str) -> bool {
    txid.len() == 64 && txid.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Prints the human-readable form to stderr so stdout stays pipe-friendly.
fn print_human_summary(tx: &TransactionInfo) {
    eprintln!("Transaction ID: {}", tx.transaction_id);
    eprintln!("Version: {}", tx.version);
    eprintln!("Locktime: {}", tx.lock_time);
    eprintln!("Size: {} bytes", tx.size_bytes);
    eprintln!("Weight: {}", tx.weight);
    eprintln!("Fee: {} satoshis", tx.fee_satoshis);

    if tx.status.confirmed {
        eprintln!("Status: Confirmed");
        if let Some(height) = tx.status.block_height {
            eprintln!("Block Height: {height}");
        }
        if let Some(ref hash) = tx.status.block_hash {
            eprintln!("Block Hash: {hash}");
        }
        if let Some(time) = tx.status.block_time {
            eprintln!("Block Time: {time}");
        }
    } else {
        eprintln!("Status: Unconfirmed");
    }

    eprintln!("\nInputs ({}):", tx.inputs.len());
    for (index, input) in tx.inputs.iter().enumerate() {
        eprintln!("  Input {index}:");
        eprintln!("    Previous transaction ID: {}", input.transaction_id);
        eprintln!("    Output index: {}", input.output_index);
        eprintln!("    Sequence: {}", input.sequence);
        if let Some(ref previous_output) = input.previous_output {
            if let Some(ref address) = previous_output.script_pubkey_address {
                eprintln!("    Address: {address}");
            }
            eprintln!("    Amount: {} satoshis", previous_output.value_satoshis);
        }
    }

    eprintln!("\nOutputs ({}):", tx.outputs.len());
    for (index, output) in tx.outputs.iter().enumerate() {
        eprintln!("  Output {index}:");
        if let Some(ref address) = output.script_pubkey_address {
            eprintln!("    Address: {address}");
        }
        eprintln!("    Amount: {} satoshis", output.value_satoshis);
        eprintln!("    Script Type: {}", output.script_pubkey_type);
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "blockstream-tx");

    let mut verbose = false;
    let mut txid_option: Option<String> = None;
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();
    let mut index = 0;

    while index < rest.len() {
        let arg = rest[index].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage(&program));
                return;
            }
            "-V" | "--version" => {
                println!("{program} {}", env!("CARGO_PKG_VERSION"));
                return;
            }
            "-v" | "--verbose" => verbose = true,
            "--txid" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, "argument --txid: expected one argument")
                });
                txid_option = Some(value.clone());
            }
            other if other.starts_with("--txid=") => {
                txid_option = Some(
                    other
                        .strip_prefix("--txid=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            other if other.starts_with('-') => {
                usage_error(&program, &format!("unrecognized arguments: {other}"));
            }
            other => {
                usage_error(
                    &program,
                    &format!("unexpected positional argument '{other}'; use --txid"),
                );
            }
        }
        index += 1;
    }

    let txid_value = txid_option.unwrap_or_else(|| {
        usage_error(&program, "--txid is required (see --help)")
    });
    let txid = txid_value.trim();
    if !valid_txid(txid) {
        usage_error(&program, "txid must be exactly 64 hexadecimal characters");
    }

    let url = format!("https://blockstream.info/api/tx/{txid}");
    let response = match get(&url) {
        Ok(response) => response,
        Err(error) => runtime_error(&format!("failed to fetch transaction data: {error}")),
    };
    if !response.status().is_success() {
        runtime_error(&format!(
            "HTTP {} - transaction not found or API error",
            response.status()
        ));
    }
    let tx_info: TransactionInfo = match response.json() {
        Ok(info) => info,
        Err(error) => runtime_error(&format!("failed to parse JSON response: {error}")),
    };

    if verbose {
        print_human_summary(&tx_info);
    }

    let report = TransactionReport {
        description: DESCRIPTION,
        transaction: &tx_info,
    };
    match to_string_pretty(&report) {
        Ok(json) => println!("{json}"),
        Err(error) => runtime_error(&format!("failed to serialize report: {error}")),
    }
}
