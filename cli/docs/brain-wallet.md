# brain-wallet

Derives a legacy P2PKH brain wallet from a passphrase. The private key is
`SHA-256(passphrase)` and the public key is uncompressed.

> **Warning:** Brain wallets are trivially brute-forced. Never use one for real
> funds.

## Synopsis

```bash
./dist/brain-wallet [-h] [-V] [--passphrase PASSPHRASE] [--network NETWORK]
```

## Options

- `--passphrase PASSPHRASE` — optional passphrase. An empty passphrase derives
  a wallet for the empty string. `--passphrase=VALUE` is also accepted.
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

Prints JSON to stdout with fields:

- `script_type` — wallet construction description
- `description` — security warning
- `address` — P2PKH address for the selected network
- `public_key` — 65-byte uncompressed public key in hex
- `private_key` — SHA-256 digest in hex
- `private_key_wif` — uncompressed WIF private key for the selected network

## Exit codes

- `0` success
- `1` runtime failure
- `2` usage error

## Examples

```bash
./dist/brain-wallet --passphrase "correct horse battery staple"
./dist/brain-wallet --passphrase="--words-starting-with-dash"
./dist/brain-wallet | jq -r .address
```
