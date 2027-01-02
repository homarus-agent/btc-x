use reqwest::blocking::get;
use serde::Deserialize;
use std::env;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::process;

/// Supported Bitcoin networks and their default Esplora API roots.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Network {
    Mainnet,
    Testnet,
    Signet,
    Regtest,
}

impl Network {
    fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "mainnet" | "main" | "bitcoin" | "btc" => Some(Self::Mainnet),
            "testnet" | "testnet3" | "testnet4" | "test" => Some(Self::Testnet),
            "signet" => Some(Self::Signet),
            "regtest" | "reg" => Some(Self::Regtest),
            _ => None,
        }
    }

    const fn default_api(self) -> &'static str {
        match self {
            Self::Mainnet => "https://blockstream.info/api",
            Self::Testnet => "https://blockstream.info/testnet/api",
            Self::Signet => "https://blockstream.info/signet/api",
            Self::Regtest => "http://127.0.0.1:3000",
        }
    }
}

const NETWORK_CHOICES: &str = "mainnet, testnet, signet, regtest";

/// Esplora API root, honouring `BTCX_API_URL` when set.
fn api_root(network: Network) -> String {
    let default = network.default_api().to_string();
    let raw = env::var("BTCX_API_URL").unwrap_or(default);
    raw.split(',')
        .map(|root| root.trim().trim_end_matches('/').to_string())
        .find(|root| !root.is_empty())
        .unwrap_or_else(|| network.default_api().to_string())
}

#[derive(Deserialize)]
struct AddressInfo {
    chain_stats: ChainStats,
}

#[derive(Deserialize)]
struct ChainStats {
    funded_txo_sum: u64,
    spent_txo_sum: u64,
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

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--network NETWORK] [--input FILE]\n\n\
         Read Bitcoin addresses (one per line) and check their balances with the\n\
         Blockstream Esplora API. Stops at the first address with a non-zero balance.\n\
         One balance line per address is written to stdout.\n\n\
         options:\n  \
         -h, --help      (flag) show this help message and exit\n  \
         -V, --version   (flag) print '{program} <version>' and exit\n  \
         --network NETWORK (STRING, optional) one of mainnet, testnet, signet\n                  \
         or regtest (default: mainnet). Both --network NETWORK and\n                  \
         --network=NETWORK accepted.\n  \
         --input FILE    (STRING, optional) input file, or '-' for stdin (the default).\n                  \
         Both --input FILE and --input=FILE accepted.\n\n\
         environment:\n  \
         BTCX_API_URL    Esplora API root (default: network API)\n\n\
         exit codes:\n\
           0  success (input processed, possibly with a funded address found)\n\
           1  runtime failure (a lookup or input read failed)\n\
           2  usage error (bad arguments or an unreadable input file)\n"
    )
}

fn usage_error(program: &str, message: &str) -> ! {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    process::exit(2);
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "blockstream-balance-loop");

    let mut input_path: Option<String> = None;
    let mut network = Network::Mainnet;
    let mut index = 0;
    let rest: Vec<String> = args.iter().skip(1).cloned().collect();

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
            "--network" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, "argument --network: expected one argument")
                });
                network = Network::parse(value).unwrap_or_else(|| {
                    usage_error(
                        &program,
                        &format!(
                            "argument --network: invalid choice: '{value}' (choose from {NETWORK_CHOICES})"
                        ),
                    )
                });
            }
            other if other.starts_with("--network=") => {
                let value = other.strip_prefix("--network=").expect("checked prefix");
                network = Network::parse(value).unwrap_or_else(|| {
                    usage_error(
                        &program,
                        &format!(
                            "argument --network: invalid choice: '{value}' (choose from {NETWORK_CHOICES})"
                        ),
                    )
                });
            }
            "--input" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, "argument --input: expected one argument")
                });
                input_path = Some(value.clone());
            }
            other if other.starts_with("--input=") => {
                input_path = Some(
                    other
                        .strip_prefix("--input=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            other if other.starts_with('-') && other != "-" => {
                usage_error(&program, &format!("unrecognized arguments: {other}"));
            }
            other => {
                usage_error(
                    &program,
                    &format!("unexpected positional argument '{other}'; use --input"),
                );
            }
        }
        index += 1;
    }

    let input_source: Box<dyn BufRead> = match input_path.as_deref() {
        None | Some("-") => Box::new(BufReader::new(io::stdin())),
        Some(path) => match File::open(path) {
            Ok(file) => Box::new(BufReader::new(file)),
            Err(error) => usage_error(&program, &format!("cannot open '{path}': {error}")),
        },
    };

    let root = api_root(network);
    let mut had_failure = false;
    for line in input_source.lines() {
        let line = match line {
            Ok(line) => line,
            Err(error) => {
                eprintln!("Error reading input: {error}");
                had_failure = true;
                break;
            }
        };
        let address = line.trim();
        if address.is_empty() {
            continue;
        }

        let url = format!("{root}/address/{address}");
        match get(&url) {
            Ok(response) => match response.json::<AddressInfo>() {
                Ok(info) => {
                    match info
                        .chain_stats
                        .funded_txo_sum
                        .checked_sub(info.chain_stats.spent_txo_sum)
                    {
                        Some(balance) => {
                            println!("Address: {address}, Balance: {balance} satoshis");
                            if balance > 0 {
                                break;
                            }
                        }
                        None => {
                            eprintln!("Error: spent outputs exceed funded outputs for {address}");
                            had_failure = true;
                        }
                    }
                }
                Err(error) => {
                    eprintln!("Error parsing JSON for address {address}: {error}");
                    had_failure = true;
                }
            },
            Err(error) => {
                eprintln!("Error fetching data for address {address}: {error}");
                had_failure = true;
            }
        }
    }

    if had_failure {
        process::exit(1);
    }
}
