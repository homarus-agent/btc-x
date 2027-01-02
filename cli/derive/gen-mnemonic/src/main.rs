//! Rust port of `gen/Generate_mnemonic.py`.
//!
//! Generates a BIP39 mnemonic together with the seed and BIP32 root key derived
//! from it. The English wordlist is built in, so no wordlist file is needed.

use btcx_gen::{cli, mnemonic};

fn main() {
    let program = cli::program_name();
    let args = cli::argv();
    let parsed = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        cli::parse_mnemonic_args(&program, &args),
    );

    cli::print_json(mnemonic::generate_report_on(
        parsed.strength,
        parsed.network,
    ));
}
