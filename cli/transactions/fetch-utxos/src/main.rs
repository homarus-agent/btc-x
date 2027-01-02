use reqwest::blocking::Client;
use reqwest::header::RETRY_AFTER;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::env;
use std::process;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_RETRIES: u32 = 3;
const DEFAULT_BACKOFF_MS: u64 = 500;
const DEFAULT_MAX_BACKOFF_MS: u64 = 30_000;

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

/// Human readable description attached to every UTXO report.
fn description(network: Network) -> &'static str {
    match network {
        Network::Mainnet => "Bitcoin UTXO set (Blockstream Esplora API, mainnet)",
        Network::Testnet => "Bitcoin UTXO set (Blockstream Esplora API, testnet)",
        Network::Signet => "Bitcoin UTXO set (Blockstream Esplora API, signet)",
        Network::Regtest => "Bitcoin UTXO set (Blockstream Esplora API, regtest)",
    }
}

/// Esplora API roots, in priority order.
///
/// `BTCX_API_URL` may hold a comma-separated list; when unset the default API
/// for the selected network is used. Each root is tried in turn, so a
/// rate-limited host does not fail the whole lookup.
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
    env_var_u64("BTCX_HTTP_TIMEOUT", 30)
}

/// Positive integer environment variable with a fallback.
fn env_var_u64(name: &str, default: u64) -> u64 {
    env::var(name)
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(default)
}

/// A small, non-cryptographic jitter so parallel callers do not retry in
/// lockstep.
fn jitter(max_ms: u64) -> u64 {
    if max_ms == 0 {
        return 0;
    }

    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| u64::from(elapsed.subsec_nanos()) % max_ms)
        .unwrap_or(0)
}

/// Reads `Retry-After` in seconds. HTTP-date values are ignored so that a
/// malformed header falls back to the normal exponential backoff.
fn retry_after_ms(response: &reqwest::blocking::Response) -> Option<u64> {
    response
        .headers()
        .get(RETRY_AFTER)?
        .to_str()
        .ok()?
        .trim()
        .parse::<u64>()
        .ok()
        .map(|seconds| seconds.saturating_mul(1_000))
}

/// Exponential backoff with jitter, capped at `max_ms`.
fn backoff_ms(base_ms: u64, max_ms: u64, attempt: u32, retry_after: Option<u64>) -> u64 {
    let delay =
        retry_after.unwrap_or_else(|| base_ms.saturating_mul(1u64 << attempt.min(16)).min(max_ms));
    delay.saturating_add(jitter(delay / 4 + 1))
}

/// Collapses a response body into a single short line for error messages.
fn one_line(text: &str) -> String {
    let compact = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if compact.chars().count() > 200 {
        let truncated: String = compact.chars().take(200).collect();
        format!("{truncated}...")
    } else {
        compact
    }
}

#[derive(Deserialize, Serialize, Debug)]
struct Utxo {
    #[serde(rename(deserialize = "txid", serialize = "transaction_id"))]
    transaction_id: String,
    #[serde(rename(deserialize = "vout", serialize = "output_index"))]
    output_index: u32,
    status: UtxoStatus,
    #[serde(rename(deserialize = "value", serialize = "value_satoshis"))]
    value_satoshis: u64,
    #[serde(default)]
    address: Option<String>,
    #[serde(default)]
    script_pubkey: Option<String>,
}

#[derive(Deserialize, Serialize, Debug)]
struct UtxoStatus {
    confirmed: bool,
    #[serde(default)]
    block_height: Option<u64>,
    #[serde(default)]
    block_hash: Option<String>,
    #[serde(default)]
    block_time: Option<u64>,
}

/// The document printed by `fetch-utxos`.
#[derive(Serialize)]
struct UtxoReport {
    description: &'static str,
    utxos: Vec<Utxo>,
}

/// Fetches the UTXO set for one address, retrying rate limits and transient
/// server errors and failing over to the next configured endpoint.
fn fetch_utxos(client: &Client, roots: &[String], address: &str) -> Result<Vec<Utxo>, String> {
    let attempts = env_var_u64("BTCX_HTTP_RETRIES", u64::from(DEFAULT_RETRIES)) as u32;
    let base_ms = env_var_u64("BTCX_HTTP_BACKOFF_MS", DEFAULT_BACKOFF_MS);
    let max_ms = env_var_u64("BTCX_HTTP_MAX_BACKOFF_MS", DEFAULT_MAX_BACKOFF_MS);
    let mut last_error = "no API endpoints configured".to_string();

    for root in roots {
        let url = format!("{root}/address/{address}/utxo");

        for attempt in 0..attempts {
            let response = match client.get(&url).send() {
                Ok(response) => response,
                Err(error) => {
                    last_error = format!("request to {root} failed: {error}");
                    if attempt + 1 < attempts {
                        let wait = backoff_ms(base_ms, max_ms, attempt, None);
                        eprintln!("warning: {last_error}; retrying in {wait} ms");
                        sleep(Duration::from_millis(wait));
                    }
                    continue;
                }
            };

            if response.status().is_success() {
                return response
                    .json::<Vec<Utxo>>()
                    .map_err(|error| format!("invalid JSON from {root} for {address}: {error}"));
            }

            let status = response.status();
            let retry_after = retry_after_ms(&response);
            let body = one_line(&response.text().unwrap_or_default());
            last_error = if body.is_empty() {
                format!("HTTP {status} from {root}")
            } else {
                format!("HTTP {status} from {root}: {body}")
            };

            // A client error other than 429 will not improve on retry, so move
            // on to the next endpoint instead of burning attempts.
            if status != StatusCode::TOO_MANY_REQUESTS && !status.is_server_error() {
                break;
            }

            // If the host asks us to wait longer than our cap, stop using it and
            // try the next endpoint rather than stalling the whole scan.
            if retry_after.is_some_and(|wait| wait > max_ms) {
                break;
            }

            if attempt + 1 < attempts {
                let wait = backoff_ms(base_ms, max_ms, attempt, retry_after);
                eprintln!("warning: {last_error}; retrying in {wait} ms");
                sleep(Duration::from_millis(wait));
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

fn usage(program: &str) -> String {
    format!(
        "usage: {program} [-h] [-V] [--network NETWORK] --address ADDRESS\n\n\
         Fetch the UTXO set for one Bitcoin address from the Blockstream Esplora\n\
         API. A single JSON report is written to stdout; warnings and errors go\n\
         to stderr.\n\n\
         options:\n  \
         -h, --help         (flag) show this help message and exit\n  \
         -V, --version      (flag) print '{program} <version>' and exit\n  \
         --network NETWORK  (STRING, optional) one of mainnet, testnet, signet\n                            \
         or regtest (default: mainnet). Both --network NETWORK and\n                            \
         --network=NETWORK accepted.\n  \
         --address ADDRESS  (STRING, required) Bitcoin address for the selected\n                            \
         network. Both --address ADDRESS and --address=ADDRESS accepted.\n\n\
         environment:\n  \
         BTCX_API_URL               comma-separated Esplora API roots (default: network API)\n  \
         BTCX_HTTP_TIMEOUT          HTTP timeout in seconds (default: 30)\n  \
         BTCX_HTTP_RETRIES          retry attempts per endpoint (default: 3)\n  \
         BTCX_HTTP_BACKOFF_MS       initial backoff in milliseconds (default: 500)\n  \
         BTCX_HTTP_MAX_BACKOFF_MS   maximum backoff in milliseconds (default: 30000)\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (network, HTTP or API error)\n\
           2  usage error (bad arguments or an invalid address)\n"
    )
}

fn usage_error(program: &str, message: &str) -> ! {
    eprintln!("{program}: error: {message}");
    eprintln!("Try '{program} --help' for more information.");
    process::exit(2);
}

/// Rejects obviously malformed addresses before any network call. Full script
/// validation is left to the API; this catches typos and option-like tokens.
fn valid_address(address: &str) -> bool {
    !address.is_empty()
        && !address.chars().any(char::is_whitespace)
        && (14..=90).contains(&address.len())
        && address.bytes().all(|byte| byte.is_ascii_alphanumeric())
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

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "fetch-utxos");

    let mut address_option: Option<String> = None;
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
            "--address" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(&program, "argument --address: expected one argument")
                });
                address_option = Some(value.clone());
            }
            other if other.starts_with("--address=") => {
                address_option = Some(
                    other
                        .strip_prefix("--address=")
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
                    &format!("unexpected positional argument '{other}'; use --address"),
                );
            }
        }
        index += 1;
    }

    let address_value =
        address_option.unwrap_or_else(|| usage_error(&program, "--address is required"));
    let address = address_value.trim();
    if !valid_address(address) {
        usage_error(&program, &format!("invalid Bitcoin address: '{address}'"));
    }
    let roots = api_roots(network);

    let client = match Client::builder()
        .timeout(Duration::from_secs(http_timeout()))
        .build()
    {
        Ok(client) => client,
        Err(error) => {
            eprintln!("Error creating HTTP client: {error}");
            process::exit(1);
        }
    };

    match fetch_utxos(&client, &roots, address) {
        Ok(utxos) => {
            let report = UtxoReport {
                description: description(network),
                utxos,
            };
            match to_string_pretty(&report) {
                Ok(json) => println!("{json}"),
                Err(error) => {
                    eprintln!("Error serializing report: {error}");
                    process::exit(1);
                }
            }
        }
        Err(error) => {
            eprintln!("Error: {error} - failed to fetch UTXOs for address {address}");
            process::exit(1);
        }
    }
}
