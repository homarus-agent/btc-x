# btc-x

A collection of Bitcoin utilities written in Rust: a small HTTP API for building
unsigned transactions, and a CLI toolkit for address derivation, mnemonics,
wallet operations, and blockchain queries.

## Disclaimer

> This is experimental beta software. It may contain bugs or
> behave unexpectedly, and it is provided "as-is" without warranties. Use it at
> your own risk, especially with real funds or real mnemonics.

## Repository layout

```
btc-x/
├── api/                 # Actix-web HTTP API (POST /create-tx)
│   ├── src/main.rs
│   ├── Cargo.toml
│   └── Dockerfile
├── cli/                 # Rust workspace with the command-line tools
│   ├── derive/          # Mnemonic and address derivation
│   │   └── lib/         # btcx_gen: shared generation library
│   ├── explorers/       # Blockstream API queries and broadcast
│   ├── transactions/    # Create, sign, fund, and estimate transactions
│   ├── src/lib/         # btcx_lib: shared Bitcoin library
│   └── scripts/         # Build and dev shell scripts
├── derivation-paths.md  # Derivation path & tools reference
└── SECURITY.md          # Vulnerability reporting policy
```

Each component has its own documentation:

- [`api/README.md`](api/README.md) — build and run, request schema, and Docker
- [`cli/README.md`](cli/README.md) — build instructions, every tool and its
  options, usage examples, tests, and dependencies

## Requirements

- [Rust](https://www.rust-lang.org/tools/install) 1.88 or newer (Cargo included)
- Optional: Docker for the API, `upx`/`strip` for smaller CLI binaries

This section is the single source of truth for toolchain requirements; the
component READMEs link back here.

## API

A minimal HTTP server that creates **unsigned** Bitcoin transactions. It shares
its transaction builder with the `create-tx` CLI tool.

- Binds to `0.0.0.0:8081` by default
- `POST /create-tx` accepts UTXOs (`txid`, `vout`, `amount`, script or address)
  and outputs (`address`, `amount` in satoshis)
- Performs coin selection, fee estimation, and change handling
- Returns `{ "tx_hex": "...", "fee": ..., "vsize": ..., "change": ... }`;
  signing is not implemented

See [`api/README.md`](api/README.md) for how to build and run it locally or with
Docker, and the full request/response schema with examples.

## CLI toolkit

The `cli/` directory is a Cargo workspace of ~26 binaries grouped by role.

| Group | What it does |
|---|---|
| `derive/` | Generate mnemonics and brain wallets, derive addresses for historical and BIP44/49/84/86 schemes |
| `transactions/` | Create, sign, fund, and fee-estimate transactions |
| `explorers/` | Query balances and transactions from Blockstream, and broadcast signed transactions |

See [`cli/README.md`](cli/README.md) for the build script and Cargo commands,
the full tool list and options, usage and pipeline examples, tests, and
dependencies.

## Development

- **Dependency Management:** Automated via Dependabot for Cargo packages
- **Dependencies:** All Rust crates defined in respective `Cargo.toml` files
- **Language:** Rust (systems programming language, memory safe)

## Security

Do not report vulnerabilities through public issues. Use GitHub's private
vulnerability reporting as described in [`SECURITY.md`](SECURITY.md).

Be careful with secrets: the CLI tools accept mnemonics and private keys on the
command line, which can leak through shell history and process listings. Prefer
test mnemonics unless you know what you are doing.

## Donations

If you find this project useful, you can support its development with Bitcoin.

```
bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d
```

Scan or tap:

![Bitcoin donation QR code](bc1q6jskxdgjevhs407gw0th2k3tkzg092hsymu72d.png)

## Disclaimer

Educational software, provided as-is with no warranties. Use at your own risk.