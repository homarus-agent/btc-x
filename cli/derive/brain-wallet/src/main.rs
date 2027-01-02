//! Rust port of `gen/Brain_wallet.py`.
//!
//! # Warning
//! Brain wallets are trivially brute forced. This exists to show how the
//! construction works; never use one for real funds.

use btcx_gen::{brain_wallet, cli};

fn main() {
    let program = cli::program_name();
    let args = cli::argv();
    let passphrase = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        cli::parse_passphrase_args(&program, &args),
    );

    cli::print_json(brain_wallet::derive(&passphrase), 4);
}
