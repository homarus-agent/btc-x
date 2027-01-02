# m-0-i

Generates pre-HD Bitcoin Core legacy P2PKH addresses derived directly from the BIP32 master key.

## Synopsis

```bash
./dist/m-0-i [-h] [-V] [-n COUNT] [--count COUNT] [mnemonic]
```

## Arguments

- `mnemonic` — optional quoted 12- or 24-word BIP39 mnemonic. Defaults to the
  public test mnemonic
  `abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon abandon about`.
- `-n COUNT`, `--count COUNT` — number of addresses to derive (default: `1`).
  `--count=N` is also accepted.
- Bare positional forms are also supported: `m-0-i 5`, `m-0-i "mnemonic" 5`,
  and `m-0-i 5 "mnemonic"`.
- `--` ends option parsing.

The BIP39 passphrase is always empty.

Derivation path: `m/0/i`  
Address scheme: Legacy P2PKH (compressed pubkey)  
Note: The account `xpub`/`xprv` values are the BIP32 master key.

## Output

Prints JSON to stdout with fields:

- `bip39_mnemonic`, `bip39_passphrase`, `bip39_seed`
- `script_type` — human-readable description of the scheme
- `xpub` — account-level extended public key (SLIP-132 prefixed when applicable)
- `xprv` — account-level extended private key (SLIP-132 prefixed when applicable)
- `addresses` — array of records with:
  - `index` — zero-based address index
  - `derivation` — BIP32 derivation path
  - `address` — mainnet address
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
./dist/m-0-i

# Three addresses from the default test mnemonic
./dist/m-0-i -n 3

# Three addresses from your mnemonic
./dist/m-0-i -n 3 "word1 word2 ... word12"

# Bare-count / bare-mnemonic forms
./dist/m-0-i 3
./dist/m-0-i "word1 word2 ... word12" 3

# Extract the addresses
./dist/m-0-i -n 3 | jq -r '.addresses[].address'
```
