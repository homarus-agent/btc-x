//! Rust port of `keygen_01.py`.
//!
//! Generates or converts a secp256k1 key into the forms used by Bitcoin v0.1:
//! uncompressed public key, P2PKH address, uncompressed WIF and the OpenSSL
//! `ECPrivateKey` DER blob stored in `wallet.dat`.
//!
//! # Warning
//! The output contains raw private keys. Never use this for real funds without
//! understanding the risks.

use btcx_gen::{cli, keygen_01, Network};

fn main() {
    let program = cli::program_name();
    let args = cli::argv();

    let mut selftest = false;
    let mut private_key: Option<String> = None;
    let mut network = Network::Mainnet;
    let mut index = 0;

    while index < args.len() {
        let arg = args[index].as_str();
        match arg {
            "-h" | "--help" => {
                println!("{}", usage(&program));
                return;
            }
            "-V" | "--version" => {
                println!("{} {}", program, env!("CARGO_PKG_VERSION"));
                return;
            }
            "--selftest" => selftest = true,
            "--private-key" => {
                index += 1;
                let value = args.get(index).unwrap_or_else(|| {
                    eprintln!("{program}: error: argument --private-key: expected one argument");
                    eprintln!("Try '{program} --help' for more information.");
                    std::process::exit(2)
                });
                private_key = Some(value.clone());
            }
            other if other.starts_with("--private-key=") => {
                private_key = Some(
                    other
                        .strip_prefix("--private-key=")
                        .expect("checked prefix")
                        .to_string(),
                );
            }
            "--network" => {
                index += 1;
                let value = args.get(index).unwrap_or_else(|| {
                    eprintln!("{program}: error: argument --network: expected one argument");
                    eprintln!("Try '{program} --help' for more information.");
                    std::process::exit(2)
                });
                network = parse_network(&program, value);
            }
            other if other.starts_with("--network=") => {
                network = parse_network(
                    &program,
                    other.strip_prefix("--network=").expect("checked prefix"),
                );
            }
            other if other.starts_with('-') => {
                eprintln!("{program}: error: unrecognized arguments: {other}");
                eprintln!("Try '{program} --help' for more information.");
                std::process::exit(2);
            }
            other => {
                eprintln!(
                    "{program}: error: unexpected positional argument '{other}'; use --private-key"
                );
                eprintln!("Try '{program} --help' for more information.");
                std::process::exit(2);
            }
        }
        index += 1;
    }

    if selftest {
        std::process::exit(run_selftest(network));
    }

    match private_key {
        Some(key) => match keygen_01::parse_secret(&key) {
            Ok(secret) => cli::print_json(keygen_01::build_on(&secret, network)),
            Err(error) => {
                eprintln!("{program}: error: {error}");
                eprintln!("Try '{program} --help' for more information.");
                std::process::exit(2);
            }
        },
        None => cli::print_json(keygen_01::generate_on(network)),
    }
}

fn parse_network(program: &str, value: &str) -> Network {
    Network::from_name(value).unwrap_or_else(|| {
        eprintln!(
            "{program}: error: argument --network: invalid choice: '{value}' (choose from {})",
            Network::CHOICES
        );
        eprintln!("Try '{program} --help' for more information.");
        std::process::exit(2)
    })
}

/// Runs the self test and prints the same lines as the Python original.
fn run_selftest(network: Network) -> i32 {
    match keygen_01::selftest_report_on(network) {
        Ok(report) => {
            let expected_address = keygen_01::selftest_address(network);
            let expected_wif = keygen_01::selftest_wif(network);
            let passed = report.address == expected_address
                && report.private_key_wif_uncompressed == expected_wif;

            println!(
                "selftest address : {} (expected {})",
                report.address, expected_address
            );
            println!(
                "selftest WIF     : {} (expected {})",
                report.private_key_wif_uncompressed, expected_wif
            );
            println!(
                "selftest result  : {}",
                if passed { "PASS" } else { "FAIL" }
            );
            i32::from(!passed)
        }
        Err(error) => {
            eprintln!("selftest error   : {error}");
            println!("selftest result  : FAIL");
            1
        }
    }
}

fn usage(program: &str) -> String {
    let indent = " ".repeat(8 + program.len());
    format!(
        "usage: {program} [-h] [-V] [--selftest] [--private-key PRIVATE_KEY_HEX]\n\
         {indent}[--network NETWORK]\n\n\
         Generate or convert a Bitcoin v0.1 style key (uncompressed pubkey, P2PKH).\n\n\
         options:\n  \
         -h, --help                (flag) show this help message and exit\n  \
         -V, --version             (flag) print '{program} <version>' and exit\n  \
         --selftest                (flag) verify against the private key 1 test vector\n  \
         --private-key PRIVATE_KEY_HEX\n                           \
         (STRING, optional) 64-hex private key; a random key is generated\n                           \
         when omitted. Both --private-key HEX and --private-key=HEX accepted.\n  \
         --network NETWORK         (STRING, optional) one of mainnet, testnet, signet\n                           \
         or regtest (default: mainnet). Both --network NETWORK and\n                           \
         --network=NETWORK accepted.\n\n\
         exit codes:\n\
           0  success (self test passed)\n\
           1  runtime failure (self test failed or an internal error)\n\
           2  usage error (bad arguments, invalid options or a bad key)\n",
        indent = indent
    )
}
