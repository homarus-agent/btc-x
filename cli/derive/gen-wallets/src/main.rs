//! Rust port of `gen_wallets.py`.
//!
//! Reads BIP39 mnemonics (one per line) from a seed file — or takes a single
//! mnemonic, BIP32 master key or WIF private key via `--key` — and derives the
//! account-level wallet for the standard BIP44 / BIP49 / BIP84 / BIP86 paths,
//! writing Electrum wallet files plus the public-only BTCPay Server import
//! data.

use btcx_gen::{cli, wallets};

fn main() {
    let program = cli::program_name();
    let options = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        wallets::parse_args(&program, &cli::argv()),
    );

    let report = match wallets::run(&options) {
        Ok(report) => report,
        Err(error) => {
            eprintln!("{error}");
            std::process::exit(1);
        }
    };

    if options.verbose {
        eprintln!();
        eprintln!(
            "Done. {} {}(s) processed, output in '{}/'.",
            report.items,
            report.item,
            options.outdir.display()
        );
    }
    if !options.watch_only {
        eprintln!("NOTE: Electrum files contain private keys. Handle them accordingly.");
    }
}
