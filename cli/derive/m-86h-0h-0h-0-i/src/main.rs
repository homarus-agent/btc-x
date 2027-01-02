//! BIP86 Taproot receive addresses.

use btcx_gen::{cli, spec};

/// One line summary printed by `--help`.
const DESCRIPTION: &str = "Generate BIP86 receive chain index m/86'/0'/0'/0/{i}.";

/// The derivation programme this tool implements.
const SPEC: spec::DerivationSpec = spec::M_86H_0H_0H_0_I;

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
