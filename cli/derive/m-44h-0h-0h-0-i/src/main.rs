//! Rust port of `gen/m-44h-0h-0h-0-i.py`.
//!
//! BIP44 external chain receive addresses.

use btcx_gen::{cli, spec};

/// One line summary printed by `--help`.
const DESCRIPTION: &str = "Generate BIP44 external chain index m/44'/0'/0'/0/{i}.";

/// The derivation programme this tool implements.
const SPEC: spec::DerivationSpec = spec::M_44H_0H_0H_0_I;

/// The Python original hard codes an empty BIP39 passphrase.
const BIP39_PASSPHRASE: &str = "";

fn main() {
    let program = cli::program_name();
    let options = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        cli::parse_derivation_args(&program, DESCRIPTION, &cli::argv()),
    );
    let report = SPEC.run_on(
        &options.mnemonic,
        BIP39_PASSPHRASE,
        options.count,
        options.network,
    );

    cli::print_json(report);
}
