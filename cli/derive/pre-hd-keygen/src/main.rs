//! Rust port of `keygen_01.py`.
//!
//! Generates or converts a secp256k1 key into the forms used by Bitcoin v0.1:
//! uncompressed public key, P2PKH address, uncompressed WIF and the OpenSSL
//! `ECPrivateKey` DER blob stored in `wallet.dat`.
//!
//! # Warning
//! The output contains raw private keys. Never use this for real funds without
//! understanding the risks.

use btcx_gen::{cli, keygen_01};

fn main() {
    let program = cli::program_name();
    let args = cli::argv();

    if let Some(first) = args.first() {
        match first.as_str() {
            "-h" | "--help" => {
                println!("{}", usage(&program));
                return;
            }
            "--selftest" => {
                std::process::exit(run_selftest());
            }
            _ => {}
        }

        if args.len() > 1 {
            eprintln!(
                "{program}: error: unrecognized arguments: {}",
                args[1..].join(" ")
            );
            eprintln!("Try '{program} --help' for more information.");
            std::process::exit(2);
        }

        match keygen_01::parse_secret(first) {
            Ok(secret) => cli::print_json(keygen_01::build(&secret), 2),
            Err(error) => {
                eprintln!("{program}: error: {error}");
                eprintln!("Try '{program} --help' for more information.");
                std::process::exit(2);
            }
        }
    } else {
        cli::print_json(keygen_01::generate(), 2);
    }
}

/// Runs the self test and prints the same lines as the Python original.
fn run_selftest() -> i32 {
    match keygen_01::selftest_report() {
        Ok(report) => {
            let passed = report.address == keygen_01::SELFTEST_ADDRESS
                && report.wif_uncompressed == keygen_01::SELFTEST_WIF;

            println!(
                "selftest address : {} (expected {})",
                report.address,
                keygen_01::SELFTEST_ADDRESS
            );
            println!(
                "selftest WIF     : {} (expected {})",
                report.wif_uncompressed,
                keygen_01::SELFTEST_WIF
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
    format!(
        "usage: {program} [-h] [--selftest] [PRIVATE_KEY_HEX]\n\n\
         Generate or convert a Bitcoin v0.1 style key (uncompressed pubkey, P2PKH).\n\n\
         positional arguments:\n  \
         PRIVATE_KEY_HEX  optional 64-hex private key; a random key is generated\n                   \
         when omitted\n\n\
         options:\n  \
         -h, --help       show this help message and exit\n  \
         --selftest       verify against the private key 1 test vector\n"
    )
}
