use reqwest::blocking::Client;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::process;
use std::time::Duration;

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

/// Esplora API roots, in priority order. `BTCX_API_URL` may hold a
/// comma-separated list; when unset the network default is used. The next root
/// is tried when one fails.
fn api_roots(network: Network) -> Vec<String> {
    let default = network.default_api().to_string();
    let raw = env::var("BTCX_API_URL").unwrap_or_else(|_| default.clone());
    let roots: Vec<String> = raw
        .split(',')
        .map(|root| root.trim().trim_end_matches('/').to_string())
        .filter(|root| !root.is_empty())
        .collect();

    if roots.is_empty() {
        vec![default]
    } else {
        roots
    }
}

/// HTTP timeout in seconds, overridable with `BTCX_HTTP_TIMEOUT`.
fn http_timeout() -> u64 {
    env::var("BTCX_HTTP_TIMEOUT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30)
}

#[derive(Deserialize, Serialize, Debug)]
struct FeeEstimates {
    #[serde(flatten)]
    estimates: HashMap<String, f64>,
}

/// Fetches fee estimates, trying each endpoint until one answers.
fn fetch_estimates(client: &Client, roots: &[String]) -> Result<FeeEstimates, String> {
    let mut last_error = "no API endpoints configured".to_string();

    for root in roots {
        let url = format!("{root}/fee-estimates");
        match client.get(&url).send() {
            Ok(response) if response.status().is_success() => {
                return response
                    .json::<FeeEstimates>()
                    .map_err(|error| format!("invalid JSON from {root}: {error}"));
            }
            Ok(response) => {
                last_error = format!("HTTP {} from {root}", response.status());
            }
            Err(error) => {
                last_error = format!("request to {root} failed: {error}");
            }
        }
    }

    Err(last_error)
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

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [-v] [--network NETWORK] [--blocks BLOCKS]\n\n\
         Fetch Bitcoin fee estimates (sat/vbyte) from the Blockstream Esplora API.\n\
         With --blocks, only that confirmation target is printed as a single number;\n\
         otherwise all targets are printed as a JSON object. Human-readable detail\n\
         goes to stderr with --verbose.\n\n\
         options:\n  \
         -h, --help      (flag) show this help message and exit\n  \
         -V, --version   (flag) print '{program} <version>' and exit\n  \
         -v, --verbose   (flag) print a human-readable summary to stderr\n  \
         --network NETWORK (STRING, optional) one of mainnet, testnet, signet\n                        \
         or regtest (default: mainnet). Both --network NETWORK and\n                        \
         --network=NETWORK accepted.\n  \
         --blocks BLOCKS (INTEGER, optional) confirmation target, e.g. 1, 3, 6, 12, 25.\n                        \
         Both --blocks N and --blocks=N accepted.\n\n\
         environment:\n  \
         BTCX_API_URL      comma-separated Esplora API roots (default: network API)\n  \
         BTCX_HTTP_TIMEOUT HTTP timeout in seconds (default: 30)\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (network, HTTP or API error)\n\
           2  usage error (bad arguments or an invalid BLOCKS value)\n"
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

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "estimate-fee");

    let mut verbose = false;
    let mut blocks_option: Option<String> = None;
    let mut network = Network::Mainnet;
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
            "--blocks" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, "argument --blocks: expected one argument")
                });
                blocks_option = Some(value.clone());
            }
            other if other.starts_with("--blocks=") => {
                blocks_option = Some(
                    other
                        .strip_prefix("--blocks=")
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
                    &format!("unexpected positional argument '{other}'; use --blocks"),
                );
            }
        }
        index += 1;
    }

    let target_blocks: Option<u32> = blocks_option.map(|value| {
        value
            .parse()
            .unwrap_or_else(|_| usage_error(&program, &format!("invalid BLOCKS target: '{value}'")))
    });

    let client = match Client::builder()
        .timeout(Duration::from_secs(http_timeout()))
        .build()
    {
        Ok(client) => client,
        Err(error) => runtime_error(&format!("failed to create HTTP client: {error}")),
    };

    let estimates = match fetch_estimates(&client, &api_roots(network)) {
        Ok(estimates) => estimates,
        Err(error) => runtime_error(&format!("{error} - failed to fetch fee estimates")),
    };

    if let Some(target) = target_blocks {
        match estimates.estimates.get(&target.to_string()) {
            Some(fee_rate) => {
                println!("{fee_rate}");
                if verbose {
                    eprintln!("Fee estimate for {target} blocks: {fee_rate:.1} sat/vByte");
                }
            }
            None => usage_error(
                &program,
                &format!("no fee estimate available for {target} blocks"),
            ),
        }
    } else {
        if verbose {
            eprintln!("Fee estimates (sat/vByte):");
            let mut keys: Vec<&String> = estimates.estimates.keys().collect();
            keys.sort_by_key(|key| key.parse::<u32>().unwrap_or(0));
            for key in keys {
                if let Some(fee_rate) = estimates.estimates.get(key) {
                    eprintln!("  {key:>3} blocks: {fee_rate:.1} sat/vByte");
                }
            }
        }
        match to_string_pretty(&estimates) {
            Ok(json) => println!("{json}"),
            Err(error) => runtime_error(&format!("failed to serialize estimates: {error}")),
        }
    }
}
