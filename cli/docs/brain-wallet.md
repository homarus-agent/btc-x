# brain-wallet

Derives a legacy P2PKH brain wallet from a passphrase. The private key is
`SHA-256(passphrase)` and the public key is uncompressed.

> **Warning:** Brain wallets are trivially brute-forced. Never use one for real
> funds.

## Synopsis

```bash
./dist/brain-wallet [-h] [-V] [--] [PASSPHRASE ...]
```

## Arguments

- `PASSPHRASE ...` — optional passphrase words, joined by spaces. An empty
  passphrase derives a wallet for the empty string.
- `--` — end of options; remaining words are treated as passphrase words.

## Output

Prints JSON to stdout with fields:

- `script_type` — wallet construction description
- `description` — security warning
- `address` — mainnet P2PKH address
- `public_key` — 65-byte uncompressed public key in hex
- `private_key` — SHA-256 digest in hex
- `private_key_wif` — uncompressed WIF private key

## Exit codes

- `0` success
- `1` runtime failure
- `2` usage error

## Examples

```bash
./dist/brain-wallet "correct horse battery staple"
./dist/brain-wallet -- --words-starting-with-dash
./dist/brain-wallet | jq -r .address
```
