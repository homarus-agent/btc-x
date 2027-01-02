//! Generate Bitcoin Core `importdescriptors` JSON from BIP39 mnemonics,
//! extended keys or WIF private keys.

use btcx_gen::{bitcoin_core_descriptors, cli};

fn main() {
    let program = cli::program_name();
    let options = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        bitcoin_core_descriptors::parse_args(&program, &cli::argv()),
    );

    if let Err(error) = bitcoin_core_descriptors::run(&options) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
