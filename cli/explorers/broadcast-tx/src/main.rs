use reqwest::blocking::Client;
use reqwest::header::RETRY_AFTER;
use reqwest::StatusCode;
use std::env;
use std::io::Read;
use std::process;
use std::thread::sleep;
use std::time::Duration;

const MAX_RETRY_WAIT_MS: u64 = 30_000;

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
/// comma-separated list; when unset the network default is used. A failed
/// broadcast is retried on the next root.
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
        "usage: {program} [-h] [-V] [-v] [-n] [--network NETWORK] --transaction-hex HEX\n\n\
         Broadcast a signed Bitcoin transaction to the Blockstream Esplora API.\n\
         Only the resulting txid is written to stdout; progress and warnings go\n\
         to stderr.\n\n\
         options:\n  \
         -h, --help                (flag) show this help message and exit\n  \
         -V, --version             (flag) print '{program} <version>' and exit\n  \
         -v, --verbose             (flag) print a success confirmation to stderr\n  \
         -n, --dry-run             (flag) validate the transaction but do not broadcast\n  \
         --network NETWORK         (STRING, optional) one of mainnet, testnet, signet\n                                    \
         or regtest (default: mainnet). Both --network NETWORK and\n                                    \
         --network=NETWORK accepted.\n  \
         --transaction-hex HEX     (STRING, required) hex-encoded transaction, or\n                                    \
         '-' to read it from stdin. Both --transaction-hex HEX and\n                                    \
         --transaction-hex=HEX accepted.\n\n\
         environment:\n  \
         BTCX_API_URL     comma-separated Esplora API roots (default: network API)\n  \
         BTCX_HTTP_TIMEOUT  HTTP timeout in seconds (default: 30)\n\n\
         exit codes:\n\
           0  success\n\
           1  runtime failure (network, HTTP or API error)\n\
           2  usage error (bad arguments or invalid transaction hex)\n"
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

fn valid_hex(value: &str) -> bool {
    !value.is_empty()
        && value.len().is_multiple_of(2)
        && value.bytes().all(|b| b.is_ascii_hexdigit())
}

fn main() {
    let args: Vec<String> = env::args().collect();
    let program = program_name(&args, "broadcast-tx");

    let mut verbose = false;
    let mut dry_run = false;
    let mut hex_option: Option<String> = None;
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
            "-n" | "--dry-run" => dry_run = true,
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
            "--transaction-hex" => {
                index += 1;
                let value = rest.get(index).unwrap_or_else(|| {
                    usage_error(
                        &program,
                        "argument --transaction-hex: expected one argument",
                    )
                });
                hex_option = Some(value.clone());
            }
            other if other.starts_with("--transaction-hex=") => {
                hex_option = Some(
                    other
                        .strip_prefix("--transaction-hex=")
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
                    &format!("unexpected positional argument '{other}'; use --transaction-hex"),
                );
            }
        }
        index += 1;
    }

    let hex_value = hex_option
        .unwrap_or_else(|| usage_error(&program, "--transaction-hex is required (see --help)"));

    let tx_hex = if hex_value == "-" {
        let mut buffer = String::new();
        if let Err(error) = std::io::stdin().read_to_string(&mut buffer) {
            usage_error(&program, &format!("failed to read stdin: {error}"));
        }
        buffer.trim().to_string()
    } else {
        hex_value.trim().to_string()
    };

    if !valid_hex(&tx_hex) {
        usage_error(
            &program,
            "transaction hex must be a non-empty, even-length hex string",
        );
    }

    if dry_run {
        eprintln!(
            "Dry run: validated {}-byte transaction; not broadcast.",
            tx_hex.len() / 2
        );
        return;
    }

    let client = match Client::builder()
        .timeout(Duration::from_secs(http_timeout()))
        .build()
    {
        Ok(client) => client,
        Err(error) => runtime_error(&format!("failed to create HTTP client: {error}")),
    };

    match broadcast(&client, &api_roots(network), &tx_hex) {
        Ok(txid) => {
            if verbose {
                eprintln!("Transaction broadcast successfully.");
            }
            println!("{}", txid.trim());
        }
        Err(error) => runtime_error(&format!("{error} - failed to broadcast transaction")),
    }
}
