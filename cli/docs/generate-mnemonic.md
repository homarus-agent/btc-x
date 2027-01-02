# generate-mnemonic

Generates a BIP39 mnemonic, its BIP39 seed, and the BIP32 master private key.

## Synopsis

```bash
./dist/generate-mnemonic [-h] [-V] [-s STRENGTH] [--strength STRENGTH]
                             [--network NETWORK]
```

## Options

- `-s STRENGTH`, `--strength STRENGTH` — mnemonic entropy in bits; one of
  `128`, `160`, `192`, `224`, `256` (default: `128`, giving 12 words)
- `--network NETWORK` — `mainnet`, `testnet`, `signet` or `regtest`
  (default: `mainnet`). `--network=NETWORK` is also accepted.
- `-h`, `--help` — show help and exit
- `-V`, `--version` — print version and exit

## Output

Prints JSON to stdout with fields:

- `description` — mnemonic style description
- `bip39_mnemonic` — generated words, space separated
- `bip39_seed` — derived BIP39 seed in hex
- `xprv` — BIP32 master extended private key (`xprv...` on mainnet, `tprv...` on test networks)

## Exit codes

- `0` success
- `1` runtime failure
- `2` usage error

## Examples

```bash
./dist/generate-mnemonic
./dist/generate-mnemonic --strength 256
./dist/generate-mnemonic --strength=192

# Derive BIP44 addresses from a generated mnemonic
./dist/generate-mnemonic \
  | jq -r .bip39_mnemonic \
  | xargs -I {} ./dist/m-44h-0h-0h-0-i -n 10 --mnemonic "{}"
```
