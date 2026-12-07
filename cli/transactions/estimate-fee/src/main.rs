use reqwest::blocking::Client;
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::process;
use std::time::Duration;

const DEFAULT_API: &str = "https://blockstream.info/api";

/// Esplora API roots, in priority order. `BTCX_API_URL` may hold a
/// comma-separated list; the next root is tried when one fails.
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

#[derive(Deserialize, Debug)]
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

fn main() {
    let args: Vec<String> = env::args().collect();

    if args.len() > 2 {
        eprintln!("Usage: {} [blocks]", args[0]);
        eprintln!("  blocks: (optional) target confirmation blocks (e.g., 1, 3, 6, 12, 25)");
        process::exit(1);
    }

    let target_blocks: Option<u32> = args.get(1).and_then(|s| s.parse().ok());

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

    let fee_estimates = match fetch_estimates(&client, &api_roots()) {
        Ok(estimates) => estimates,
        Err(error) => {
            eprintln!("Error: {error} - Failed to fetch fee estimates");
            process::exit(1);
        }
    };

    if let Some(target) = target_blocks {
        // Show fee for a specific target
        let target_key = target.to_string();
        if let Some(fee_rate) = fee_estimates.estimates.get(&target_key) {
            // Convert from sat/vByte (the API returns sat/vByte)
            println!(
                "Fee estimate for {} blocks: {:.1} sat/vByte",
                target, fee_rate
            );
        } else {
            eprintln!("No fee estimate available for {} blocks", target);
            process::exit(1);
        }
    } else {
        // Show all fee estimates
        println!("Fee estimates (sat/vByte):");
        let mut sorted_keys: Vec<&String> = fee_estimates.estimates.keys().collect();
        sorted_keys.sort_by_key(|k| k.parse::<u32>().unwrap_or(0));
        for key in sorted_keys {
            if let Ok(blocks) = key.parse::<u32>() {
                let fee_rate = fee_estimates.estimates.get(key).unwrap();
                println!("  {:>3} blocks: {:.1} sat/vByte", blocks, fee_rate);
            }
        }
    }
}
