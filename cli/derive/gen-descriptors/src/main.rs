//! Generate Bitcoin output descriptors from BIP39 mnemonics, extended keys or
//! WIF private keys.

use btcx_gen::{cli, descriptor};

fn main() {
    let program = cli::program_name();
    let options = cli::resolve(
        &program,
        env!("CARGO_PKG_VERSION"),
        descriptor::parse_args(&program, &cli::argv()),
    );

    if let Err(error) = descriptor::run(&options) {
        eprintln!("{error}");
        std::process::exit(1);
    }
}
