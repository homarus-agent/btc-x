//! BIP49 P2SH-wrapped P2WPKH change addresses.

use btcx_gen::{cli, spec};

/// One line summary printed by `--help`.
const DESCRIPTION: &str = "Generate BIP49 change chain index m/49'/0'/0'/1/{i}.";

/// The derivation programme this tool implements.
const SPEC: spec::DerivationSpec = spec::M_49H_0H_0H_1_I;

/// The BIP39 passphrase (empty string).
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
