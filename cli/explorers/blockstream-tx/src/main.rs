use reqwest::blocking::get;
use serde::Deserialize;
use std::env;
use std::process;

#[derive(Deserialize, serde::Serialize)]
struct TxInput {
    txid: String,
    vout: u32,
    prevout: Option<TxOutput>,
    scriptsig: String,
    scriptsig_asm: String,
    witness: Option<Vec<String>>,
    sequence: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct TxOutput {
    scriptpubkey: String,
    scriptpubkey_asm: String,
    scriptpubkey_type: String,
    scriptpubkey_address: Option<String>,
    value: u64,
}

#[derive(Deserialize, serde::Serialize)]
struct TransactionInfo {
    txid: String,
    version: u32,
    locktime: u32,
    vin: Vec<TxInput>,
    vout: Vec<TxOutput>,
    size: u32,
    weight: u32,
    fee: u64,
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
const STYLE: &str = "Blockstream Esplora transaction (mainnet)";

/// Adds the `style` marker without changing the rest of the transaction shape.
#[derive(serde::Serialize)]
struct TransactionReport<'a> {
    style: &'static str,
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

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-v] [--] <txid>\n\n\
         Look up a Bitcoin transaction by txid using the Blockstream Esplora API.\n\
         The JSON report is written to stdout; human-readable detail goes to stderr\n\
         only with --verbose.\n\n\
         positional arguments:\n  \
         txid          (STRING, required) 64 hexadecimal characters\n\n\
         options:\n  \
         -h, --help    (flag) show this help message and exit\n  \
         -V, --version (flag) print '{program} <version>' and exit\n  \
         -v, --verbose (flag) print a human-readable summary to stderr\n  \
         --            end of options\n\n\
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
    eprintln!("Transaction ID: {}", tx.txid);
    eprintln!("Version: {}", tx.version);
    eprintln!("Locktime: {}", tx.locktime);
    eprintln!("Size: {} bytes", tx.size);
    eprintln!("Weight: {}", tx.weight);
    eprintln!("Fee: {} satoshis", tx.fee);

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

    eprintln!("\nInputs ({}):", tx.vin.len());
    for (index, input) in tx.vin.iter().enumerate() {
        eprintln!("  Input {index}:");
        eprintln!("    Previous TXID: {}", input.txid);
        eprintln!("    Vout: {}", input.vout);
        eprintln!("    Sequence: {}", input.sequence);
        if let Some(ref prevout) = input.prevout {
            if let Some(ref address) = prevout.scriptpubkey_address {
                eprintln!("    Address: {address}");
            }
            eprintln!("    Amount: {} satoshis", prevout.value);
        }
    }

    eprintln!("\nOutputs ({}):", tx.vout.len());
    for (index, output) in tx.vout.iter().enumerate() {
        eprintln!("  Output {index}:");
        if let Some(ref address) = output.scriptpubkey_address {
            eprintln!("    Address: {address}");
        }
        eprintln!("    Amount: {} satoshis", output.value);
        eprintln!("    Script Type: {}", output.scriptpubkey_type);
    }
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "blockstream-tx");

    let mut verbose = false;
    let mut after_terminator = false;
    let mut positionals: Vec<String> = Vec::new();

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
                "-v" | "--verbose" => {
                    verbose = true;
                    continue;
                }
                "--" => {
                    after_terminator = true;
                    continue;
                }
                other if other.starts_with('-') => {
                    usage_error(&program, &format!("unrecognized arguments: {other}"));
                }
                _ => {}
            }
        }
        positionals.push(arg.clone());
    }

    if positionals.len() != 1 {
        usage_error(&program, "exactly one txid is required (see --help)");
    }
    let txid = positionals[0].trim();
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
        style: STYLE,
        transaction: &tx_info,
    };
    match serde_json::to_string_pretty(&report) {
        Ok(json) => println!("{json}"),
        Err(error) => runtime_error(&format!("failed to serialize report: {error}")),
    }
}
