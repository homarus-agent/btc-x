# gen-descriptors

Generates Bitcoin output descriptors from BIP39 mnemonics, a BIP32 extended
key (`xprv` / `xpub`, including SLIP-132 variants), or a compressed WIF
private key.

Public read-only descriptors are the default. Private descriptors are only
included when `--private` is explicitly passed and the input contains private
material.

## Synopsis

```bash
./dist/gen-descriptors [-h] [-V] [-v] [--input INPUT] [--key KEY]
                       [--mnemonic MNEMONIC] [--outdir DIR | -o DIR | --output DIR]
                       [--passphrase PASSPHRASE] [--account ACCOUNT]
                       [--purpose PURPOSE] [--script-type SCRIPT_TYPE]
                       [--network NETWORK] [--testnet | --no-testnet] [--private | --no-private]
                       [--origin ORIGIN] [--verbose | --no-verbose]
```

## Options

- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit
- `-v`, `--verbose`, `--no-verbose` — print progress to stderr
- `--input INPUT` — seed file with one BIP39 mnemonic per line
- `--key KEY` — inline BIP39 mnemonic, BIP32 extended key, or compressed WIF
  private key. Accepts `xprv`/`xpub`, `yprv`/`ypub`, `zprv`/`zpub`,
  `tprv`/`tpub`, `uprv`/`upub`, and `vprv`/`vpub`; SLIP-132 prefixes are
  normalised to canonical `xprv`/`xpub` or `tprv`/`tpub` inside descriptors.
- `--mnemonic MNEMONIC` — inline BIP39 mnemonic
- `--outdir DIR`, `-o DIR`, `--output DIR` — write `descriptors.json` and
  `descriptors.txt` instead of printing JSON to stdout
- `--passphrase PASSPHRASE` — BIP39 passphrase for mnemonic input
- `--account ACCOUNT` — account index, `0..2147483647` (default: `0`)
- `--purpose PURPOSE` — comma-separated purposes from `44`, `49`, `84`, `86`
  (default: all). Repeatable.
- `--script-type SCRIPT_TYPE` — comma-separated `p2pkh`, `p2sh-p2wpkh`,
  `p2wpkh`, `p2tr` (default: all). Repeatable; mutually exclusive with
  `--purpose`.
- `--origin ORIGIN` — key origin for account-level or WIF `--key` input, for
  example `73c5da0a/84'/0'/0'` or `[73c5da0a/84'/0'/0']`. Root fingerprint is
  taken from this value.
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--testnet`, `--no-testnet` — shorthand for `--network testnet` /
  `--network mainnet`; uses coin type `1'` and `tpub`/`tprv` keys off mainnet
- `--private`, `--no-private` — include private descriptors (default: public
  read-only only)

`--input`, `--key` and `--mnemonic` are mutually exclusive. With none of them,
the public test mnemonic is used.

## Supported descriptors

For a derived account key the tool emits receive (`/0/*`) and change (`/1/*`)
descriptors for:

- BIP44: `pkh([origin]xpub.../0/*)#checksum`
- BIP49: `sh(wpkh([origin]xpub.../0/*))#checksum`
- BIP84: `wpkh([origin]xpub.../0/*)#checksum`
- BIP86: `tr([origin]xpub.../0/*)#checksum`

Descriptors always use canonical `xpub`/`tpub` keys and include BIP380
checksums. When derived from a mnemonic or master `xprv`, the descriptor key
origin includes the root fingerprint and full account path. An arbitrary
account-level `xpub`/`xprv` does not encode its full hardened path, so no
origin is included unless `--origin` is supplied.

WIF input produces single-key descriptors without wildcards and without a
change descriptor. Uncompressed WIF keys are rejected.

## Output

### stdout

When `--outdir` is omitted, pretty-printed JSON (four-space indent) is written
to stdout:

```json
{
    "network": "mainnet",
    "watch_only": true,
    "wallets": [
        {
            "purpose": 84,
            "script_type": "native segwit (P2WPKH)",
            "root_fingerprint": "73c5da0a",
            "account_path": "m/84'/0'/0'",
            "key_origin": "73c5da0a/84'/0'/0'",
            "xpub": "xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V",
            "descriptors": {
                "receive": "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/0/*)#...",
                "change": "wpkh([73c5da0a/84'/0'/0']xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V/1/*)#..."
            }
        }
    ]
}
```

When `--private` is set, each entry also includes `xprv` and
`private_descriptors`. Public mode never emits seed material, `xprv`, private
keys, WIF, or private descriptors.

### `--outdir`

Writes `descriptors.json` and `descriptors.txt` into the directory. Files are
created with mode `0600` when `--private` is used. stdout is empty.

## Exit codes

- `0` success
- `1` runtime failure (I/O, mnemonic or derivation error)
- `2` usage error (bad arguments, invalid options or out-of-range value)

## Examples

```bash
# Public read-only descriptors for all four script types
./dist/gen-descriptors --mnemonic "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"

# Only native SegWit and Taproot descriptors, pretty JSON on stdout
./dist/gen-descriptors --purpose 84,86

# Public descriptors from an account-level xpub with a supplied origin
./dist/gen-descriptors --key xpub6CatWdiZiodmUeTDp8LT5or8nmbKNcuyvz7WyksVFkKB4RHwCD3XyuvPEbvqAQY3rAPshWcMLoP2fMFMKHPJ4ZeZXYVUhLv1VMrjPC7PW6V \
  --purpose 84 --origin "73c5da0a/84'/0'/0'"

# Also emit private descriptors
./dist/gen-descriptors --purpose 84 --private

# Testnet descriptors into a directory
./dist/gen-descriptors --testnet --outdir descriptors

# Seed file input
./dist/gen-descriptors --input test-seeds.txt --outdir descriptors
```
