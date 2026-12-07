use reqwest::blocking::Client;
use reqwest::header::RETRY_AFTER;
use reqwest::StatusCode;
use std::env;
use std::process;
use std::thread::sleep;
use std::time::Duration;

const DEFAULT_API: &str = "https://blockstream.info/api";
const MAX_RETRY_WAIT_MS: u64 = 30_000;

/// Esplora API roots, in priority order. `BTCX_API_URL` may hold a
/// comma-separated list; a failed broadcast is retried on the next root.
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
    env::var("BTCX_HTTP_TIMEOUT")
        .ok()
        .and_then(|value| value.parse().ok())
        .filter(|value| *value > 0)
        .unwrap_or(30)
}

/// Reads `Retry-After` in seconds; HTTP-date values are ignored.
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

/// Broadcasts the raw transaction, retrying rate limits once per endpoint and
/// falling over to the next endpoint.
fn broadcast(client: &Client, roots: &[String], tx_hex: &str) -> Result<String, String> {
    let mut last_error = "no API endpoints configured".to_string();

    for root in roots {
        let url = format!("{root}/tx");

        for attempt in 0..2 {
            let response = match client.post(&url).body(tx_hex.to_string()).send() {
                Ok(response) => response,
                Err(error) => {
                    last_error = format!("request to {root} failed: {error}");
                    if attempt == 0 {
                        sleep(Duration::from_secs(1));
                    }
                    continue;
                }
            };

            if response.status().is_success() {
                return response
                    .text()
                    .map_err(|error| format!("error reading response from {root}: {error}"));
            }

            let status = response.status();
            let retry_after = retry_after_ms(&response);
            let body = one_line(&response.text().unwrap_or_default());
            last_error = if body.is_empty() {
                format!("HTTP {status} from {root}")
            } else {
                format!("HTTP {status} from {root}: {body}")
            };

            if status != StatusCode::TOO_MANY_REQUESTS && !status.is_server_error() {
                break;
            }

            if attempt == 0 {
                let wait = retry_after.unwrap_or(1_000).min(MAX_RETRY_WAIT_MS);
                eprintln!("warning: {last_error}; retrying in {wait} ms");
                sleep(Duration::from_millis(wait));
            }
        }
    }

    Err(last_error)
}

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() != 2 {
        eprintln!("Usage: {} <signed_transaction_hex>", args[0]);
        process::exit(1);
    }

    let tx_hex = args[1].trim();
    if tx_hex.is_empty() {
        eprintln!("Error: transaction hex cannot be empty");
        process::exit(1);
    }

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

    match broadcast(&client, &api_roots(), tx_hex) {
        Ok(txid) => {
            println!("Transaction broadcasted successfully!");
            println!("Transaction ID (txid): {}", txid.trim());
        }
        Err(error) => {
            eprintln!("Error: {error} - Failed to broadcast transaction");
            process::exit(1);
        }
    }
}
