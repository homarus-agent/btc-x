# gen-bitcoin-core-descriptors

Generates Bitcoin Core `importdescriptors` JSON from BIP39 mnemonics, a BIP32
extended key (`xprv` / `xpub`, including SLIP-132 variants), or a compressed WIF
private key.

It accepts the same parameters as [`gen-descriptors`](gen-descriptors.md), but
formats the output as the JSON array expected by Bitcoin Core's
`importdescriptors` RPC: one active receive descriptor (`internal: false`) and
one active change descriptor (`internal: true`) per derived script type, each
with range `[0, 999]` and timestamp `0`.

Public read-only descriptors are the default. Private descriptors are only
included when `--private` is passed and the input contains private material.

## Synopsis

```bash
./dist/gen-bitcoin-core-descriptors [-h] [-V] [-v] [--input INPUT] [--key KEY]
                                    [--mnemonic MNEMONIC]
                                    [--outdir DIR | -o DIR | --output DIR]
                                    [--passphrase PASSPHRASE] [--account ACCOUNT]
                                    [--purpose PURPOSE] [--script-type SCRIPT_TYPE]
                                    [--network NETWORK] [--testnet | --no-testnet]
                                    [--private | --no-private]
                                    [--origin ORIGIN] [--verbose | --no-verbose]
```

## Options

All options and validation rules are shared with `gen-descriptors`:

- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit
- `-v`, `--verbose`, `--no-verbose` — print progress to stderr
- `--input INPUT` — seed file with one BIP39 mnemonic per line
- `--key KEY` — inline BIP39 mnemonic, BIP32 extended key, or compressed WIF
- `--mnemonic MNEMONIC` — inline BIP39 mnemonic
- `--outdir DIR`, `-o DIR`, `--output DIR` — write
  `bitcoin-core-descriptors.json` instead of printing to stdout
- `--passphrase PASSPHRASE` — BIP39 passphrase for mnemonic input
- `--account ACCOUNT` — account index, `0..2147483647` (default: `0`)
- `--purpose PURPOSE` — comma-separated `44`, `49`, `84`, `86` (default: all)
- `--script-type SCRIPT_TYPE` — `p2pkh`, `p2sh-p2wpkh`, `p2wpkh`, `p2tr`
- `--origin ORIGIN` — key origin for account-level or WIF `--key` input
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--testnet`, `--no-testnet` — shorthand for `--network testnet` /
  `--network mainnet`; uses testnet coin type and `tpub`/`tprv` keys off mainnet
- `--private`, `--no-private` — emit private descriptors (default: public only)

## Output

Descriptor key origins use `h` hardened markers and BIP380 checksums, matching
Bitcoin Core notation. Receive descriptors have `internal: false`; change
descriptors have `internal: true`. Every entry has `active: true`, `range:
[0, 999]`, and `timestamp: 0`.

```json
[
    {
        "desc": "wpkh([73c5da0a/84h/0h/0h]xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#afwvtk2s",
        "active": true,
        "internal": false,
        "range": [
            0,
            999
        ],
        "timestamp": 0
    },
    {
        "desc": "wpkh([73c5da0a/84h/0h/0h]xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/1/*)#vatdkr6g",
        "active": true,
        "internal": true,
        "range": [
            0,
            999
        ],
        "timestamp": 0
    }
]
```

With `--outdir`, files are created with mode `0600` when `--private` is used.
WIF input produces a single receive descriptor because there is no change
chain.

## Exit codes

- `0` success
- `1` runtime failure (I/O, mnemonic or derivation error)
- `2` usage error (bad arguments, invalid options or out-of-range value)

## Examples

```bash
# BIP84 public receive + change descriptors as Core JSON
./dist/gen-bitcoin-core-descriptors --purpose 84

# All four script types into a file
./dist/gen-bitcoin-core-descriptors --outdir descriptors

# Public descriptors from an account-level xpub with origin
./dist/gen-bitcoin-core-descriptors \
  --key xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V \
  --purpose 84 --origin "73c5da0a/84h/0h/0h"

# Private descriptors
./dist/gen-bitcoin-core-descriptors --purpose 84 --private
```
