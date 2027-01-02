# gen-electrum-wallets

Generates Electrum wallet files and BTCPay Server import data from BIP39
mnemonics, a BIP32 master private key, or a WIF private key.

## Synopsis

```bash
./dist/gen-electrum-wallets [-h] [-V] [-v] [--input INPUT] [--key KEY]
                            [--outdir OUTDIR] [-o OUTPUT]
                            [--passphrase PASSPHRASE] [--account ACCOUNT]
                            [--network NETWORK] [--testnet | --no-testnet]
                            [--watch-only | --no-watch-only]
```

## Options

- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit
- `-v`, `--verbose` — print per-item progress to stderr
- `--input INPUT` — seed file with one BIP39 mnemonic per line (default:
  `test-seeds.txt`)
- `--key KEY` — inline BIP39 mnemonic, BIP32 master key (`xprv...`), or WIF
  private key; overrides `--input`
- `--outdir DIR`, `-o DIR`, `--output DIR` — output directory (default:
  `wallets`)
- `--passphrase PASSPHRASE` — BIP39 passphrase applied to all seeds
- `--account ACCOUNT` — account index, `0..2147483647` (default: `0`)
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `--testnet`, `--no-testnet` — shorthand for `--network testnet` /
  `--network mainnet` — use testnet coin type and key versions
- `--watch-only`, `--no-watch-only` — omit private keys from Electrum files

## Outputs

stdout is empty. Warnings and progress go to stderr.

For each seed and purpose (`44`, `49`, `84`) it writes:

- `seedNN_<fingerprint>_bip44.electrum.json` — legacy P2PKH
- `seedNN_<fingerprint>_bip49.electrum.json` — nested SegWit P2SH-P2WPKH
- `seedNN_<fingerprint>_bip84.electrum.json` — native SegWit P2WPKH

Each Electrum file uses the standard `keystore` layout with `xpub`, `xprv`,
`derivation`, `root_fingerprint`, and `pw_hash_version`.

It also writes:

- `btcpay-import.json` — public-only BTCPay import entries with `seed_line`,
  `seed_index`, `root_fingerprint`, `purpose`, `script_type`,
  `account_key_path`, `extended_public_key`, and `derivation_scheme`
- `btcpay-import.txt` — human-readable import instructions
- `imported_<address>.electrum.json` — when `--key` is a WIF private key

## Exit codes

- `0` success
- `1` runtime failure (I/O or derivation error)
- `2` usage error (bad arguments, invalid options or out-of-range value)

## Examples

```bash
# Build Electrum + BTCPay wallet files from a seed file
./dist/gen-electrum-wallets --input test-seeds.txt --outdir wallets

# Watch-only Electrum files (no private keys)
./dist/gen-electrum-wallets --watch-only

# Testnet coin type / key versions
./dist/gen-electrum-wallets --testnet

# Optional passphrase and account index
./dist/gen-electrum-wallets --passphrase "secret" --account 1

# Inline mnemonic
./dist/gen-electrum-wallets --key "abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about"

# Inline BIP32 master private key
./dist/gen-electrum-wallets --key xprv9s21ZrQH143K3QTDL4LXw2F7HEK3wJUD2nW2nRk4stbPy6cq3jPPqjiChkVvvNKmPGJxWUtg6LnF5kejMRNNU3TGtRBeJgk33yuGBxrMPHi

# Inline WIF private key
./dist/gen-electrum-wallets --key KwDiBf89QgGbjEhKnhXJuH7LrciVrZi3qYjgd9M7rFU73sVHnoWn
```
