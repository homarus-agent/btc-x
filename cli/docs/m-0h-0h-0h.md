# m-0h-0h-0h

Generates Bitcoin Core pre-BIP44 HD legacy P2PKH addresses.

## Synopsis

```bash
./dist/m-0h-0h-0h [-h] [-V] [-n COUNT] [--count COUNT] [--mnemonic MNEMONIC]
    [--network NETWORK]
```

## Arguments

- `--mnemonic MNEMONIC` — optional quoted 12- or 24-word BIP39 mnemonic.
  Defaults to the public test mnemonic
  `abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about`.
  `--mnemonic=MNEMONIC` is also accepted.
- `-n COUNT`, `--count COUNT` — number of addresses to derive (default: `1`).
  `--count=N` is also accepted.
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.

The BIP39 passphrase is always empty.

Derivation path: `m/0'/0'/0'`  
Address scheme: Legacy P2PKH (compressed pubkey)  
Note: This template has no trailing address index; every requested entry repeats the same address at the fixed path.

## Output

Prints JSON to stdout with fields:

- `bip39_mnemonic`, `bip39_passphrase`, `bip39_seed`
- `script_type` — human-readable description of the scheme
- `xpub` — account-level extended public key (SLIP-132 prefixed when applicable)
- `xprv` — account-level extended private key (SLIP-132 prefixed when applicable)
- `addresses` — array of records with:
  - `index` — zero-based address index
  - `derivation` — BIP32 derivation path
  - `address` — address encoded for the selected network
  - `public_key` — compressed public key in hex
  - `private_key` — raw 32-byte private key in hex
  - `private_key_wif` — compressed WIF private key

## Exit codes

- `0` success
- `1` runtime failure (invalid mnemonic or derivation error)
- `2` usage error (bad arguments, invalid options or out-of-range value)

## Examples

```bash
# One address from the default test mnemonic
./dist/m-0h-0h-0h

# Three addresses from the default test mnemonic
./dist/m-0h-0h-0h -n 3

# Three addresses from your mnemonic
./dist/m-0h-0h-0h -n 3 --mnemonic "word1 word2 ... word12"

# Equals form for either option
./dist/m-0h-0h-0h --count=3 --mnemonic="word1 word2 ... word12"

# Extract the addresses
./dist/m-0h-0h-0h -n 3 | jq -r '.addresses[].address'
```
