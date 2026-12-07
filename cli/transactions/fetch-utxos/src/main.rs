use reqwest::blocking::Client;
use reqwest::header::RETRY_AFTER;
use reqwest::StatusCode;
use serde::{Deserialize, Serialize};
use std::env;
use std::io;
use std::process;
use std::thread::sleep;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const DEFAULT_API: &str = "https://blockstream.info/api";
const DEFAULT_RETRIES: u32 = 3;
const DEFAULT_BACKOFF_MS: u64 = 500;
const DEFAULT_MAX_BACKOFF_MS: u64 = 30_000;

/// Human readable description attached to every UTXO report.
const STYLE: &str = "Bitcoin UTXO set (Blockstream Esplora API, mainnet)";

/// Esplora API roots, in priority order.
///
/// `BTCX_API_URL` may hold a comma-separated list. Each root is tried in turn,
/// so a rate-limited host does not fail the whole lookup.
fn api_roots() -> Vec<String> {
    let raw = env::var("BTCX_API_URL").unwrap_or_else(|_| DEFAULT_API.to_string());
    let roots: Vec<String> = raw
        .split(',')
        .map(|root| root.trim().trim_end_matches('/').to_string())
        .filter(|root| !root.is_empty())
        .collect();

    if roots.is_empty() {
        vec![DEFAULT_API.to_string()]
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
    txid: String,
    vout: u32,
    status: UtxoStatus,
    value: u64,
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
    style: &'static str,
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

fn main() -> io::Result<()> {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("Usage: {} <address>", args[0]);
        process::exit(1);
    }

    let address = args[1].trim();
    let roots = api_roots();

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
                style: STYLE,
                utxos,
            };
            let json = serde_json::to_string_pretty(&report).map_err(io::Error::other)?;
            println!("{json}");
            Ok(())
        }
        Err(error) => {
            eprintln!("Error: {error} - Failed to fetch UTXOs for address {address}");
            process::exit(1);
        }
    }
}
