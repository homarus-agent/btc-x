# Bitcoin Tools (btcx_tools)

**Disclaimer: Use at Your Own Risk** This is experimental beta software and may contain bugs or exhibit unexpected behavior. Use of this software is entirely at your own discretion and risk. See the full [project disclaimer](../README.md#disclaimer).

A comprehensive collection of Bitcoin utilities written in Rust, featuring command-line tools for Bitcoin address generation, mnemonics, wallet operations, and blockchain queries.

## Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) 1.88 or newer (see the top-level [Requirements](../README.md#requirements))

## Quick Start

### Building & Installation

#### One-command build (recommended)

The project includes a convenient build script that compiles **all** tools in release mode and places the binaries in the `dist/` directory. Run it from this `cli/` directory:

```bash
./scripts/build/build.sh --release
```

What it does:

- Builds all crates in release mode
- Copies binaries to ./dist/
- Strips debug symbols (if strip is available)
- Applies UPX compression (if upx is installed – optional)

#### Alternative: Build manually

Every crate is a workspace member, so a plain workspace build works:

```bash
cargo build --workspace            # debug
cargo build --workspace --release  # release
```

Individual tools can still be built on their own:

```bash
cargo build --release -p generate-mnemonic
cargo build --release -p m-44h-0h-0h-0-i
cargo build --release -p all-address-types
```

**Recommendation:** Use `./scripts/build/build.sh --release` — it's faster and keeps everything organized in one place.

The build script supports several options:

```bash
# Show help and usage information
./scripts/build/build.sh --help

# Build debug binaries (default)
./scripts/build/build.sh

# Build release binaries (recommended for production)
./scripts/build/build.sh --release

# Clean build directories and rebuild
./scripts/build/build.sh --clean --release

```

Per-program usage documentation is available in [`docs/README.md`](docs/README.md).

## Tests

```bash
cargo test --workspace
```

`derive/lib/tests/golden.rs` compares every generation tool against a fixture in
`derive/lib/tests/fixtures/`. Those fixtures were captured from the equivalent
`btc-py-scripts/gen/*.py` scripts, so the tests assert the Rust ports reproduce
the Python implementation exactly.

## Dependencies

### Key Dependencies

- `secp256k1` - Elliptic curve cryptography for Bitcoin
- `bitcoin` - Bitcoin library (addresses, BIP32 extended keys, WIF, SegWit/Taproot)
- `bip39` - BIP39 mnemonic parsing, generation and seed derivation
- `serde` & `serde_json` - Serialization
- `thiserror` - Error type definitions

### Development

Shared development conventions for the whole repository are documented in the
top-level [Development](../README.md#development) section.

## Probability Note

This project is primarily for educational purposes. The odds of finding an address with some bitcoins in it per cycle are approximately 2.94×10⁻³¹ to 1, assuming there are about 100 million seeds in use. This probability is extremely low, reflecting the vastness of the seed space and the security of Bitcoin's design. Alternatively, as a ratio, the odds are 1 to 3.4×10³⁰.

## License

See the top-level [License](../README.md#license) section.

## Contributing

See the top-level [Contributing](../README.md#contributing) section.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.