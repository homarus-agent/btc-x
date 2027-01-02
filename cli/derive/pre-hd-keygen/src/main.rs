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

    // Help, version and the self test are global flags: they work in any
    // position, not just as the first argument.
    if args.iter().any(|arg| arg == "-h" || arg == "--help") {
        println!("{}", usage(&program));
        return;
    }
    if args.iter().any(|arg| arg == "-V" || arg == "--version") {
        println!("{} {}", program, env!("CARGO_PKG_VERSION"));
        return;
    }
    if args.iter().any(|arg| arg == "--selftest") {
        std::process::exit(run_selftest());
    }

    // `--` ends option parsing; at most one positional key is accepted.
    let mut positional: Option<&str> = None;
    let mut after_terminator = false;
    for arg in &args {
        if !after_terminator && arg == "--" {
            after_terminator = true;
            continue;
        }
        if (!after_terminator && arg.starts_with('-')) || positional.is_some() {
            eprintln!("{program}: error: unrecognized arguments: {arg}");
            eprintln!("Try '{program} --help' for more information.");
            std::process::exit(2);
        }
        positional = Some(arg);
    }

    match positional {
        Some(key) => match keygen_01::parse_secret(key) {
            Ok(secret) => cli::print_json(keygen_01::build(&secret)),
            Err(error) => {
                eprintln!("{program}: error: {error}");
                eprintln!("Try '{program} --help' for more information.");
                std::process::exit(2);
            }
        },
        None => cli::print_json(keygen_01::generate()),
    }
}

/// Runs the self test and prints the same lines as the Python original.
fn run_selftest() -> i32 {
    match keygen_01::selftest_report() {
        Ok(report) => {
            let passed = report.address == keygen_01::SELFTEST_ADDRESS
                && report.private_key_wif_uncompressed == keygen_01::SELFTEST_WIF;

            println!(
                "selftest address : {} (expected {})",
                report.address,
                keygen_01::SELFTEST_ADDRESS
            );
            println!(
                "selftest WIF     : {} (expected {})",
                report.private_key_wif_uncompressed,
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
        "usage: {program} [-h] [-V] [--selftest] [--] [PRIVATE_KEY_HEX]\n\n\
         Generate or convert a Bitcoin v0.1 style key (uncompressed pubkey, P2PKH).\n\n\
         positional arguments:\n  \
         PRIVATE_KEY_HEX  (STRING, optional) 64-hex private key; a random key\n                   \
         is generated when omitted\n\n\
         options:\n  \
         -h, --help       (flag) show this help message and exit\n  \
         -V, --version    (flag) print '{program} <version>' and exit\n  \
         --selftest       (flag) verify against the private key 1 test vector\n  \
         --               end of options\n\n\
         exit codes:\n\
           0  success (self test passed)\n\
           1  runtime failure (self test failed or an internal error)\n\
           2  usage error (bad arguments, invalid options or a bad key)\n"
    )
}
